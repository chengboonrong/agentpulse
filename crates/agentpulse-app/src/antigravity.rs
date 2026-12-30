//! Account quota from the user's Antigravity CLI, only on explicit request.
//! Its Gemini pool is independent of a Gemini CLI subscription.
use std::io::{ErrorKind, Read};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use chrono::DateTime;
use serde_json::Value;

const MAX_BYTES: u64 = 64 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug)]
pub struct Balance {
    pub group: String,
    pub minutes: u64,
    pub remaining_percent: f64,
    pub reset_s: Option<i64>,
}

pub enum Quota {
    NotInstalled,
    Ready,
    Checking(async_channel::Sender<()>),
    Failed,
    Loaded(Reading),
}

pub struct Reading {
    pub at_ms: i64,
    pub balances: Vec<Balance>,
}

pub fn initial() -> Quota {
    if executable().is_some() {
        Quota::Ready
    } else {
        Quota::NotInstalled
    }
}

fn executable() -> Option<PathBuf> {
    // Finder's PATH usually omits both Homebrew and the CLI installer.
    let local = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/bin/agy"));
    first_executable(
        local
            .into_iter()
            .chain(["/opt/homebrew/bin/agy", "/usr/local/bin/agy"].map(PathBuf::from)),
    )
}

/// The first regular file this user may execute.
fn first_executable(paths: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    paths.into_iter().find(|p| {
        p.is_absolute()
            && p.is_file()
            && std::ffi::CString::new(p.as_os_str().as_bytes())
                // SAFETY: a NUL-terminated path that access(2) only reads.
                .is_ok_and(|c| unsafe { libc::access(c.as_ptr(), libc::X_OK) } == 0)
    })
}

pub fn refresh(cancel: async_channel::Receiver<()>) -> Option<Reading> {
    let path = executable()?;
    let invoke = |args: &[&str], timeout| {
        let mut command = Command::new(&path);
        command
            .current_dir("/")
            .args(args)
            .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
        run(command, timeout, &cancel)
    };
    // Older CLIs can interpret an unknown subcommand as a prompt.
    let version = invoke(&["--version"], Duration::from_secs(3))?;
    if !supports_usage(std::str::from_utf8(&version).ok()?) {
        return None;
    }
    let balances = parse(&invoke(&["usage", "--json"], TIMEOUT)?)?;
    Some(Reading {
        at_ms: crate::hub::now_ms(),
        balances,
    })
}

fn supports_usage(version: &str) -> bool {
    let mut parts = version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .map(str::parse::<u32>);
    matches!((parts.next(), parts.next(), parts.next()),
        (Some(Ok(a)), Some(Ok(b)), Some(Ok(c))) if (a,b,c) >= (1,5,22))
}

// Drain while the child runs. Neither an oversized reply nor a descendant
// holding stdout open should block the app. Never log CLI output.
fn run(
    mut command: Command,
    timeout: Duration,
    cancel: &async_channel::Receiver<()>,
) -> Option<Vec<u8>> {
    if !cancel.is_empty() || cancel.is_closed() {
        return None;
    }
    let (mut reader, writer) = UnixStream::pair().ok()?;
    reader.set_nonblocking(true).ok()?;
    let mut child = command
        .process_group(0)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(OwnedFd::from(writer))
        .spawn()
        .ok()?;
    drop(command);
    let start = Instant::now();
    let mut bytes = Vec::new();
    let pid = child.id() as libc::pid_t;
    let mut complete = false;
    while start.elapsed() < timeout && cancel.is_empty() && !cancel.is_closed() {
        // WNOWAIT keeps the leader's PID reserved until group cleanup, including
        // when a helper has inherited stdout and the CLI has already exited.
        // SAFETY: info is writable, zeroed so a no-event return has si_pid 0.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let flags = libc::WEXITED | libc::WNOHANG | libc::WNOWAIT;
        if unsafe { libc::waitid(libc::P_PID, child.id(), &mut info, flags) } != 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == ErrorKind::Interrupted {
                continue;
            }
            if error.raw_os_error() == Some(libc::ECHILD) {
                return None;
            }
            break;
        }
        let left = MAX_BYTES + 1 - bytes.len() as u64;
        match (&mut reader).take(left).read_to_end(&mut bytes) {
            Err(e) if e.kind() != ErrorKind::WouldBlock => break,
            _ if bytes.len() as u64 > MAX_BYTES => break,
            _ if info.si_pid == pid => {
                complete = true;
                break;
            }
            _ => std::thread::sleep(Duration::from_millis(40)),
        }
    }
    // SAFETY: process_group(0) created a private group led by this unreaped
    // child. Never signal the app's group or a pre-existing CLI session.
    unsafe { libc::killpg(pid, libc::SIGKILL) };
    // The leader may have left its group. Still unreaped, so its PID is ours.
    if !complete {
        let _ = child.kill();
    }
    let status = child.wait().ok()?;
    (complete && status.success()).then_some(bytes)
}

fn parse(bytes: &[u8]) -> Option<Vec<Balance>> {
    let reply: Value = serde_json::from_slice(bytes).ok()?;
    let command = &reply["command"];
    if reply["status"] != "SUCCESS" || command["name"] != "usage" {
        return None;
    }
    let mut balances = Vec::new();
    for group in command["data"]["groups"].as_array()? {
        let Some(name) = group["name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 96 && !s.contains(char::is_control))
        else {
            continue;
        };
        for bucket in group["buckets"].as_array().into_iter().flatten() {
            let minutes = match bucket["window"].as_str() {
                Some("5h") => 300,
                Some("weekly") => 10_080,
                _ => continue,
            };
            let Some(fraction) = bucket["remaining_fraction"].as_f64() else {
                continue;
            };
            // Absent or false only: any other value, null too, is not a balance to show.
            let enabled = matches!(bucket.get("disabled"), None | Some(Value::Bool(false)));
            if !enabled || !(0.0..=1.0).contains(&fraction) {
                continue;
            }
            let reset_s = match &bucket["reset_time"] {
                Value::Null => None,
                Value::String(s) if s.is_empty() => None,
                v => match v
                    .as_str()
                    .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                {
                    Some(t) => Some(t.timestamp()),
                    None => continue,
                },
            };
            balances.push(Balance {
                group: name.to_owned(),
                minutes,
                remaining_percent: fraction * 100.,
                reset_s,
            });
            if balances.len() == 32 {
                return Some(balances);
            }
        }
    }
    (!balances.is_empty()).then_some(balances)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(command: Command, timeout: Duration) -> Option<Vec<u8>> {
        let (_tx, rx) = async_channel::bounded(1);
        super::run(command, timeout, &rx)
    }

    #[test]
    fn quota_is_per_group_and_missing_is_not_zero() {
        let balances = parse(
            br#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[
            {"name":"Gemini Models","buckets":[
                {"window":"weekly","remaining_fraction":0.75,"reset_time":"2026-12-29T10:50:07Z"},
                {"window":"5h","remaining_fraction":0},
                {"window":"weekly","disabled":true,"remaining_fraction":1},
                {"window":"weekly","disabled":"true","remaining_fraction":0.75},
                {"window":"weekly","disabled":null,"remaining_fraction":0.33},
                {"window":"5h","disabled":false,"remaining_fraction":0.25}]},
            {"name":"Claude and GPT models","buckets":[
                {"window":"5h","remaining_fraction":1},
                {"window":"weekly"},{"window":"5h","remaining_fraction":1.2},
                {"window":"5h","remaining_fraction":0.5,"reset_time":"bad"}]}
        ]}}}"#,
        )
        .unwrap();
        assert_eq!(balances.len(), 4);
        assert_eq!(balances[0].minutes, 10_080);
        assert_eq!(balances[0].remaining_percent, 75.);
        assert_eq!(balances[0].reset_s, Some(1798541407));
        assert_eq!(balances[1].remaining_percent, 0.);
        assert_eq!(balances[2].remaining_percent, 25.);
        assert_eq!(balances[3].group, "Claude and GPT models");
        assert_eq!(balances[3].minutes, 300);
        assert_eq!(balances[3].remaining_percent, 100.);
        assert_eq!(balances[3].reset_s, None);
        assert!(parse(br#"{"status":"ERROR"}"#).is_none());
        assert!(
            parse(br#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[]}}}"#)
                .is_none()
        );
    }

    #[test]
    fn a_file_that_cannot_run_does_not_hide_a_later_install() {
        use std::os::unix::fs::PermissionsExt;
        // Execute permission for others only, not for the owner running the check.
        let others = std::env::temp_dir().join(format!("agy-others-{}", std::process::id()));
        std::fs::write(&others, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&others, std::fs::Permissions::from_mode(0o601)).unwrap();
        // /etc/hosts is a regular file without execute permission.
        let found = first_executable([others.clone(), "/etc/hosts".into(), "/bin/sh".into()]);
        std::fs::remove_file(&others).unwrap();
        assert_eq!(found, Some(PathBuf::from("/bin/sh")));
        assert_eq!(first_executable([PathBuf::from("/etc/hosts")]), None);
    }

    #[test]
    fn unsupported_versions_never_receive_a_usage_command() {
        assert!(!supports_usage("1.5.21"));
        assert!(!supports_usage("unknown"));
        assert!(supports_usage("1.5.22"));
        assert!(supports_usage("1.6.4\n"));
    }

    #[test]
    fn a_helper_holding_stdout_does_not_outlive_the_check() {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "sleep 5 & echo $!"]);
        let output = run(command, TIMEOUT).unwrap();
        let pid = std::str::from_utf8(&output)
            .unwrap()
            .trim()
            .parse::<i32>()
            .unwrap();
        let start = Instant::now();
        // SAFETY: signal zero tests existence without sending a signal.
        while unsafe { libc::kill(pid, 0) } == 0 {
            assert!(
                start.elapsed() < Duration::from_secs(2),
                "helper still running"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn bounds_output_time_and_exit_status() {
        let command = |name, args: &[&str]| {
            let mut cmd = Command::new(name);
            cmd.args(args);
            cmd
        };
        assert_eq!(
            run(command("/bin/echo", &["ok"]), TIMEOUT).unwrap(),
            b"ok\n"
        );
        assert!(run(command("/usr/bin/false", &[]), TIMEOUT).is_none());
        assert!(run(command("/usr/bin/yes", &[]), TIMEOUT).is_none());
        assert!(run(command("/bin/sleep", &["10"]), Duration::from_millis(80)).is_none());
    }
}
