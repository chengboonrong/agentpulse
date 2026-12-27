//! CPU and memory of each agent's process tree.

use std::collections::{HashMap, HashSet};
use std::mem::size_of;
use std::time::Instant;

use agentpulse_core::{LiveSession, ProcessIdentity, ResourceUsage};

/// Start times are whole seconds, and the agent and the OS read them at
/// slightly different moments.
const START_TOLERANCE_S: u64 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ProcInfo {
    pub ppid: Option<u32>,
    /// Unix seconds.
    pub start_time_s: u64,
    /// Percent of one core since the previous sample. A process first seen in
    /// this sample counts all its CPU time if it started after the previous
    /// sample, and reads 0 otherwise (its earlier time is not attributable).
    pub cpu_percent: f32,
    pub rss_bytes: u64,
}

#[derive(Clone, Debug, Default)]
pub struct ProcTable {
    pub procs: HashMap<u32, ProcInfo>,
    /// False for the first sample: CPU is a delta and needs two samples.
    pub cpu_valid: bool,
}

pub struct Sampler {
    /// CPU time in nanoseconds at the previous sample, keyed by process
    /// identity so that a reused PID does not inherit another process's time.
    prev_cpu_ns: HashMap<(u32, u64), u64>,
    prev_at: Option<Instant>,
    /// Wall clock of the previous sample, whole Unix seconds (rounded down).
    prev_wall_s: Option<u64>,
    /// Nanoseconds per `ri_*_time` tick (mach absolute time units).
    ns_per_tick: f64,
}

impl Default for Sampler {
    fn default() -> Self {
        Self::new()
    }
}

impl Sampler {
    // libc deprecates mach_timebase_info in favour of the mach2 crate; the
    // call is stable and one dependency is enough.
    #[allow(deprecated)]
    pub fn new() -> Self {
        let mut tb = libc::mach_timebase_info { numer: 0, denom: 0 };
        // SAFETY: `tb` is a valid out-pointer.
        let ok = unsafe { libc::mach_timebase_info(&mut tb) } == 0 && tb.denom != 0;
        Self {
            prev_cpu_ns: HashMap::new(),
            prev_at: None,
            prev_wall_s: None,
            ns_per_tick: if ok {
                f64::from(tb.numer) / f64::from(tb.denom)
            } else {
                1.0
            },
        }
    }

    /// Snapshot of every process visible to this user. Processes whose
    /// bsdinfo cannot be read are skipped; if only rusage fails the process is
    /// kept (its parent link is needed) with 0 CPU and 0 RSS.
    pub fn sample(&mut self) -> ProcTable {
        let now = Instant::now();
        let wall_ns = self
            .prev_at
            .map(|t| now.duration_since(t).as_nanos() as f64);
        let mut cpu_ns = HashMap::new();
        let mut procs = HashMap::new();
        for pid in list_pids() {
            let Some((ppid, start_time_s)) = bsd_info(pid) else {
                continue;
            };
            let (ticks, rss_bytes) = rusage(pid).unwrap_or((0.0, 0));
            let key = (pid, start_time_s);
            // A process that started after the previous sample accrued all of
            // its CPU time since then. Start times are whole seconds, so it
            // counts as new only from the previous sample's second onwards.
            let started_since = self.prev_wall_s.is_some_and(|p| start_time_s >= p);
            let prev = match self.prev_cpu_ns.get(&key) {
                Some(&prev) => Some(prev as f64),
                None if started_since => Some(0.0),
                None => None,
            };
            let (cpu, cpu_percent) = self.cpu_usage(ticks, prev, wall_ns);
            cpu_ns.insert(key, cpu);
            procs.insert(
                pid,
                ProcInfo {
                    ppid: Some(ppid),
                    start_time_s,
                    cpu_percent,
                    rss_bytes,
                },
            );
        }
        let cpu_valid = self.prev_at.is_some();
        self.prev_cpu_ns = cpu_ns;
        self.prev_at = Some(now);
        self.prev_wall_s = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs());
        ProcTable { procs, cpu_valid }
    }

    fn cpu_usage(&self, ticks: f64, prev_ns: Option<f64>, wall_ns: Option<f64>) -> (u64, f32) {
        let cpu = ticks * self.ns_per_tick;
        let percent = match (prev_ns, wall_ns) {
            (Some(prev), Some(w)) if w > 0.0 => ((cpu - prev).max(0.0) / w * 100.0) as f32,
            _ => 0.0,
        };
        (cpu as u64, percent)
    }
}

fn list_pids() -> Vec<u32> {
    // SAFETY: a null buffer asks for the number of pids.
    let n = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    if n <= 0 {
        return Vec::new();
    }
    // Slack for processes that start between the two calls.
    let mut pids = vec![0 as libc::pid_t; n as usize + 64];
    let bytes = (pids.len() * size_of::<libc::pid_t>()) as libc::c_int;
    // SAFETY: the buffer holds `bytes` bytes. The call returns the pid count.
    let got = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), bytes) };
    pids.truncate(got.max(0) as usize);
    pids.into_iter()
        .filter(|&p| p > 0)
        .map(|p| p as u32)
        .collect()
}

fn bsd(pid: u32) -> Option<libc::proc_bsdinfo> {
    // SAFETY: proc_bsdinfo is plain data; the kernel fills at most its size.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = size_of::<libc::proc_bsdinfo>() as libc::c_int;
    let got = unsafe {
        libc::proc_pidinfo(
            pid as libc::c_int,
            libc::PROC_PIDTBSDINFO,
            0,
            (&mut info as *mut libc::proc_bsdinfo).cast(),
            size,
        )
    };
    (got == size).then_some(info)
}

fn bsd_info(pid: u32) -> Option<(u32, u64)> {
    bsd(pid).map(|i| (i.pbi_ppid, i.pbi_start_tvsec))
}

/// A process and the paths of the files it has open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenFiles {
    pub pid: u32,
    /// Unix seconds, as reported by the OS.
    pub start_time_s: u64,
    pub paths: Vec<String>,
}

/// Every process whose executable name (the kernel's 16-byte `p_comm`) is
/// `name`. Walks the whole process table, so callers should not do it every
/// tick. Processes owned by other users are not visible and are left out.
pub fn processes_named(name: &str) -> Vec<ProcessIdentity> {
    processes_where(|comm| comm == name.as_bytes())
}

/// Every process whose executable name (`p_comm`, at most 16 bytes) `keep`
/// accepts. Same cost and visibility as [`processes_named`].
pub fn processes_where(keep: impl Fn(&[u8]) -> bool) -> Vec<ProcessIdentity> {
    list_pids()
        .into_iter()
        .filter_map(|pid| {
            let info = bsd(pid)?;
            let comm: Vec<u8> = info
                .pbi_comm
                .iter()
                .take_while(|&&c| c != 0)
                .map(|&c| c as u8)
                .collect();
            keep(&comm).then_some(ProcessIdentity {
                pid,
                start_time_s: info.pbi_start_tvsec,
            })
        })
        .collect()
}

/// The open file paths of `p` that `keep` accepts, or None when it has
/// exited or its PID now belongs to another process.
pub fn open_files(p: ProcessIdentity, keep: impl Fn(&str) -> bool) -> Option<OpenFiles> {
    let start = bsd(p.pid)?.pbi_start_tvsec;
    (start == p.start_time_s).then(|| OpenFiles {
        pid: p.pid,
        start_time_s: start,
        paths: open_paths(p.pid).into_iter().filter(|f| keep(f)).collect(),
    })
}

/// `struct proc_fileinfo` from <sys/proc_info.h>; libc does not define it.
#[repr(C)]
struct ProcFileInfo {
    openflags: u32,
    status: u32,
    offset: libc::off_t,
    kind: i32,
    guardflags: u32,
}

/// `struct vnode_fdinfowithpath` from <sys/proc_info.h>.
#[repr(C)]
struct VnodeFdInfoWithPath {
    pfi: ProcFileInfo,
    pvip: libc::vnode_info_path,
}

/// `PROC_PIDFDVNODEPATHINFO` from <sys/proc_info.h>.
const PROC_PIDFDVNODEPATHINFO: libc::c_int = 2;

/// Paths of the vnodes (files, directories) `pid` has open.
fn open_paths(pid: u32) -> Vec<String> {
    let pid = pid as libc::c_int;
    let entry = size_of::<libc::proc_fdinfo>();
    // SAFETY: a null buffer asks for the size the fd list needs.
    let need =
        unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, std::ptr::null_mut(), 0) };
    if need <= 0 {
        return vec![];
    }
    // Slack for files opened between the two calls.
    let mut fds: Vec<libc::proc_fdinfo> = Vec::with_capacity(need as usize / entry + 16);
    let bytes = (fds.capacity() * entry) as libc::c_int;
    // SAFETY: the buffer has room for `bytes` bytes; the call returns how many it filled.
    let got = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDLISTFDS,
            0,
            fds.as_mut_ptr().cast(),
            bytes,
        )
    };
    // SAFETY: the kernel initialised the first `got` bytes, whole entries only.
    unsafe { fds.set_len(got.max(0) as usize / entry) };
    fds.iter()
        .filter(|f| f.proc_fdtype == libc::PROX_FDTYPE_VNODE as u32)
        .filter_map(|f| {
            // SAFETY: plain data; the kernel fills at most `size` bytes.
            let mut info: VnodeFdInfoWithPath = unsafe { std::mem::zeroed() };
            let size = size_of::<VnodeFdInfoWithPath>() as libc::c_int;
            let got = unsafe {
                libc::proc_pidfdinfo(
                    pid,
                    f.proc_fd,
                    PROC_PIDFDVNODEPATHINFO,
                    (&mut info as *mut VnodeFdInfoWithPath).cast(),
                    size,
                )
            };
            if got != size {
                return None;
            }
            path_of(&info.pvip)
        })
        .collect()
}

fn path_of(v: &libc::vnode_info_path) -> Option<String> {
    let raw: Vec<u8> = v
        .vip_path
        .as_flattened()
        .iter()
        .take_while(|&&c| c != 0)
        .map(|&c| c as u8)
        .collect();
    String::from_utf8(raw).ok()
}

/// The working directory of `p`, or None when it has exited, its PID now
/// belongs to another process, or it is not readable (another user's).
pub fn cwd(p: ProcessIdentity) -> Option<String> {
    if bsd(p.pid)?.pbi_start_tvsec != p.start_time_s {
        return None;
    }
    // SAFETY: plain data; the kernel fills at most `size` bytes.
    let mut info: libc::proc_vnodepathinfo = unsafe { std::mem::zeroed() };
    let size = size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
    let got = unsafe {
        libc::proc_pidinfo(
            p.pid as libc::c_int,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            (&mut info as *mut libc::proc_vnodepathinfo).cast(),
            size,
        )
    };
    (got == size).then(|| path_of(&info.pvi_cdir)).flatten()
}

/// (user + system CPU time in mach ticks, resident bytes)
fn rusage(pid: u32) -> Option<(f64, u64)> {
    // SAFETY: rusage_info_v2 is plain data; RUSAGE_INFO_V2 fills exactly it.
    let mut ri: libc::rusage_info_v2 = unsafe { std::mem::zeroed() };
    let rc = unsafe {
        libc::proc_pid_rusage(
            pid as libc::c_int,
            libc::RUSAGE_INFO_V2,
            (&mut ri as *mut libc::rusage_info_v2).cast(),
        )
    };
    (rc == 0).then(|| {
        (
            (ri.ri_user_time + ri.ri_system_time) as f64,
            ri.ri_resident_size,
        )
    })
}

/// The identity of the process behind `live`, or None when the PID is gone or
/// now belongs to a different process (PID reuse).
pub fn verify(table: &ProcTable, live: &LiveSession) -> Option<ProcessIdentity> {
    let p = table.procs.get(&live.pid)?;
    let ok = if let Some(recorded) = live.proc_start_s {
        p.start_time_s.abs_diff(recorded) <= START_TOLERANCE_S
    } else if let Some(started_ms) = live.started_at_ms {
        // A process cannot start after the session it hosts.
        i128::from(p.start_time_s) * 1000
            <= i128::from(started_ms) + 1000 * START_TOLERANCE_S as i128
    } else {
        false
    };
    ok.then_some(ProcessIdentity {
        pid: live.pid,
        start_time_s: p.start_time_s,
    })
}

/// Each process under a valid root (start time matches), mapped to its
/// nearest root PID. Roots map to themselves.
pub fn roots_of(table: &ProcTable, roots: &[ProcessIdentity]) -> HashMap<u32, u32> {
    let valid: HashSet<u32> = roots
        .iter()
        .filter(|r| {
            table
                .procs
                .get(&r.pid)
                .is_some_and(|p| p.start_time_s == r.start_time_s)
        })
        .map(|r| r.pid)
        .collect();
    let mut out = HashMap::new();
    for (&pid, info) in &table.procs {
        let mut seen = HashSet::new();
        let (mut cur, mut p) = (pid, info);
        let root = loop {
            if valid.contains(&cur) {
                break Some(cur);
            }
            // The visited set stops parent cycles.
            let Some(parent) = p.ppid else { break None };
            let Some(next) = table.procs.get(&parent) else {
                break None;
            };
            if !seen.insert(cur) {
                break None;
            }
            (cur, p) = (parent, next);
        };
        if let Some(r) = root {
            out.insert(pid, r);
        }
    }
    out
}

/// Resource usage per root, keyed by root PID. Each process counts toward
/// exactly one root: its nearest ancestor (or itself) that is a root.
pub fn attribute(table: &ProcTable, roots: &[ProcessIdentity]) -> HashMap<u32, ResourceUsage> {
    let owner = roots_of(table, roots);
    let mut out: HashMap<u32, ResourceUsage> = owner
        .values()
        .map(|&pid| {
            let usage = ResourceUsage {
                cpu_percent: table.cpu_valid.then_some(0.0),
                rss_bytes: 0,
                process_count: 0,
            };
            (pid, usage)
        })
        .collect();
    for (pid, root) in &owner {
        let info = &table.procs[pid];
        if let Some(u) = out.get_mut(root) {
            u.rss_bytes += info.rss_bytes;
            u.process_count += 1;
            if let Some(c) = &mut u.cpu_percent {
                *c += info.cpu_percent;
            }
        }
    }
    out
}

/// What the kernel reports about a process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcDetails {
    /// The executable name (`p_comm`).
    pub name: String,
    pub uid: u32,
}

/// Name and owner of `p`, or None when it has exited or its PID now belongs
/// to another process.
pub fn details(p: ProcessIdentity) -> Option<ProcDetails> {
    let info = bsd(p.pid)?;
    (info.pbi_start_tvsec == p.start_time_s).then(|| ProcDetails {
        name: String::from_utf8_lossy(
            &info
                .pbi_comm
                .iter()
                .take_while(|&&c| c != 0)
                .map(|&c| c as u8)
                .collect::<Vec<u8>>(),
        )
        .into_owned(),
        uid: info.pbi_uid,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Term,
    Kill,
}

/// Sends `s` to `p` after checking its start time. `Ok(false)` when the
/// process is gone or its PID was reused; nothing is sent then.
pub fn signal(p: ProcessIdentity, s: Signal) -> std::io::Result<bool> {
    // ponytail: the check and the kill are not atomic, so a PID reused in
    // between is still possible. macOS has no pidfd to close that gap.
    // A pid of 0 or above i32::MAX would make kill target a process group.
    let Some(pid) = libc::pid_t::try_from(p.pid).ok().filter(|&n| n > 0) else {
        return Ok(false);
    };
    if bsd(p.pid).is_none_or(|i| i.pbi_start_tvsec != p.start_time_s) {
        return Ok(false);
    }
    let sig = match s {
        Signal::Term => libc::SIGTERM,
        Signal::Kill => libc::SIGKILL,
    };
    // SAFETY: kill has no memory-safety preconditions.
    if unsafe { libc::kill(pid, sig) } == 0 {
        return Ok(true);
    }
    let err = std::io::Error::last_os_error();
    if err.raw_os_error() == Some(libc::ESRCH) {
        Ok(false)
    } else {
        Err(err)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressure {
    Normal,
    Warn,
    Critical,
}

/// Reads a fixed-size sysctl value by name.
fn sysctl<T: Copy>(name: &str) -> Option<T> {
    let name = std::ffi::CString::new(name).ok()?;
    // SAFETY: callers use plain-data types; the kernel writes at most `len` bytes.
    let mut v: T = unsafe { std::mem::zeroed() };
    let mut len = size_of::<T>();
    let rc = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&mut v as *mut T).cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    (rc == 0 && len == size_of::<T>()).then_some(v)
}

/// The system memory pressure level.
pub fn memory_pressure() -> Option<Pressure> {
    match sysctl::<i32>("kern.memorystatus_vm_pressure_level")? {
        1 => Some(Pressure::Normal),
        2 => Some(Pressure::Warn),
        4 => Some(Pressure::Critical),
        _ => None,
    }
}

/// Swap in use, in bytes.
pub fn swap_used_bytes() -> Option<u64> {
    sysctl::<libc::xsw_usage>("vm.swapusage").map(|x| x.xsu_used)
}

/// Swap allocated, in bytes.
pub fn swap_total_bytes() -> Option<u64> {
    sysctl::<libc::xsw_usage>("vm.swapusage").map(|x| x.xsu_total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentpulse_core::LiveState;

    fn p(ppid: Option<u32>, start: u64, cpu: f32, rss: u64) -> ProcInfo {
        ProcInfo {
            ppid,
            start_time_s: start,
            cpu_percent: cpu,
            rss_bytes: rss,
        }
    }

    fn table(procs: &[(u32, ProcInfo)], cpu_valid: bool) -> ProcTable {
        ProcTable {
            procs: procs.iter().copied().collect(),
            cpu_valid,
        }
    }

    fn id(pid: u32, start_time_s: u64) -> ProcessIdentity {
        ProcessIdentity { pid, start_time_s }
    }

    fn live(pid: u32, proc_start_s: Option<u64>, started_at_ms: Option<i64>) -> LiveSession {
        LiveSession {
            session_id: "s".into(),
            pid,
            proc_start_s,
            started_at_ms,
            state: LiveState::Idle,
            project_path: None,
            shared_process: false,
        }
    }

    const T: u64 = 1_700_000_000;

    #[test]
    fn verify_detects_pid_reuse() {
        let t = table(&[(100, p(None, T + 500, 0.0, 1))], true);
        assert_eq!(verify(&t, &live(100, Some(T), None)), None);
        let t = table(&[(100, p(None, T + 2, 0.0, 1))], true);
        assert_eq!(verify(&t, &live(100, Some(T), None)), Some(id(100, T + 2)));
        let t = table(&[(100, p(None, T - 2, 0.0, 1))], true);
        assert_eq!(verify(&t, &live(100, Some(T), None)), Some(id(100, T - 2)));
        let t = table(&[(100, p(None, T + 3, 0.0, 1))], true);
        assert_eq!(verify(&t, &live(100, Some(T), None)), None);
    }

    #[test]
    fn verify_falls_back_to_session_start() {
        let session_ms = (T as i64) * 1000;
        let before = table(&[(100, p(None, T - 3600, 0.0, 1))], true);
        assert_eq!(
            verify(&before, &live(100, None, Some(session_ms))),
            Some(id(100, T - 3600))
        );
        let after = table(&[(100, p(None, T + 10, 0.0, 1))], true);
        assert_eq!(verify(&after, &live(100, None, Some(session_ms))), None);
        assert_eq!(verify(&before, &live(100, None, None)), None);
        assert_eq!(verify(&before, &live(999, Some(T), Some(session_ms))), None);
    }

    fn tree() -> ProcTable {
        table(
            &[
                (10, p(Some(1), T, 1.0, 100)),
                (11, p(Some(10), T, 2.0, 200)),
                (12, p(Some(10), T, 4.0, 400)),
                (13, p(Some(12), T, 8.0, 800)),
                (20, p(Some(1), T, 16.0, 1600)),
            ],
            true,
        )
    }

    #[test]
    fn tree_sums_descendants_only() {
        let r = attribute(&tree(), &[id(10, T)]);
        assert_eq!(r.len(), 1);
        let u = r[&10];
        assert_eq!(u.process_count, 4);
        assert_eq!(u.rss_bytes, 1500);
        assert_eq!(u.cpu_percent, Some(15.0));
    }

    #[test]
    fn nested_roots_do_not_double_count() {
        let r = attribute(&tree(), &[id(10, T), id(12, T)]);
        assert_eq!((r[&10].process_count, r[&10].rss_bytes), (2, 300));
        assert_eq!((r[&12].process_count, r[&12].rss_bytes), (2, 1200));
        assert_eq!(r[&10].cpu_percent, Some(3.0));
        assert_eq!(r[&12].cpu_percent, Some(12.0));
        assert_eq!(r.values().map(|u| u.rss_bytes).sum::<u64>(), 1500);
    }

    #[test]
    fn stale_or_missing_roots_are_omitted() {
        let r = attribute(&tree(), &[id(10, T + 1), id(77, T), id(20, T)]);
        assert_eq!(r.keys().copied().collect::<Vec<_>>(), vec![20]);
    }

    #[test]
    fn cycles_and_missing_parents_terminate() {
        let t = table(
            &[
                (10, p(Some(1), T, 1.0, 100)),
                (30, p(Some(31), T, 1.0, 1)),
                (31, p(Some(30), T, 1.0, 1)),
                (40, p(Some(999), T, 1.0, 1)),
            ],
            true,
        );
        let r = attribute(&t, &[id(10, T)]);
        assert_eq!(r[&10].process_count, 1);
    }

    #[test]
    fn cpu_is_none_until_valid() {
        let mut t = tree();
        t.cpu_valid = false;
        let u = attribute(&t, &[id(10, T)])[&10];
        assert_eq!(u.cpu_percent, None);
        assert_eq!(u.rss_bytes, 1500);
    }

    #[test]
    fn sampler_sees_current_process() {
        let mut s = Sampler::new();
        let first = s.sample();
        assert!(!first.cpu_valid);
        let me = first.procs[&std::process::id()];
        assert!(me.rss_bytes > 0);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert!(me.start_time_s <= now && now - me.start_time_s < 3600);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(s.sample().cpu_valid);
    }

    #[test]
    fn open_files_finds_a_file_this_process_holds() {
        let dir = tempfile_dir();
        let path = dir.join("rollout-synthetic.jsonl");
        let _held = std::fs::File::create(&path).unwrap();
        let real = std::fs::canonicalize(&path).unwrap();
        let real = real.to_str().unwrap();
        let me = std::process::id();
        assert!(open_paths(me).iter().any(|p| p == real));

        let info = bsd(me).unwrap();
        let comm: String = info
            .pbi_comm
            .iter()
            .take_while(|&&c| c != 0)
            .map(|&c| c as u8 as char)
            .collect();
        let found = processes_named(&comm);
        let id = *found.iter().find(|p| p.pid == me).unwrap();
        assert_eq!(id.start_time_s, info.pbi_start_tvsec);
        let mine = open_files(id, |p| p.ends_with(".jsonl")).unwrap();
        assert!(mine.paths.iter().any(|p| p == real));
        assert!(mine.paths.iter().all(|p| p.ends_with(".jsonl")));
        // A reused PID (different start time) is not the same process.
        let reused = ProcessIdentity {
            start_time_s: id.start_time_s - 1,
            ..id
        };
        assert_eq!(open_files(reused, |_| true), None);
        assert!(processes_named("no-such-process-name").is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cwd_of_this_process() {
        let me = std::process::id();
        let id = ProcessIdentity {
            pid: me,
            start_time_s: bsd(me).unwrap().pbi_start_tvsec,
        };
        let want = std::fs::canonicalize(std::env::current_dir().unwrap()).unwrap();
        assert_eq!(cwd(id).map(std::path::PathBuf::from), Some(want));
        let reused = ProcessIdentity {
            start_time_s: id.start_time_s - 1,
            ..id
        };
        assert_eq!(cwd(reused), None);
    }

    fn tempfile_dir() -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("agentpulse-fd-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    struct Child(std::process::Child);

    impl Child {
        fn busy() -> Self {
            Self(
                std::process::Command::new("/usr/bin/yes")
                    .stdout(std::process::Stdio::piped())
                    .spawn()
                    .unwrap(),
            )
        }

        fn wait_for_work(&mut self) {
            use std::io::Read;
            use std::time::Duration;

            // Drain more than a pipe buffer so yes must run. Keep the reader
            // open through the next sample so yes stays alive.
            let mut stdout = self.0.stdout.take().unwrap();
            std::thread::scope(|scope| {
                let (tx, rx) = std::sync::mpsc::channel();
                let reader = &mut stdout;
                scope.spawn(move || {
                    let _ = tx.send(reader.read_exact(&mut vec![0; 1024 * 1024]));
                });
                match rx.recv_timeout(Duration::from_secs(5)) {
                    Ok(result) => result.expect("read yes output"),
                    Err(err) => {
                        // Close the only writer before the scope joins the reader.
                        let _ = self.0.kill();
                        panic!("waiting for yes output: {err}");
                    }
                }
            });
            self.0.stdout = Some(stdout);
        }
    }

    impl Drop for Child {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn cpu_of(t: &ProcTable, c: &Child) -> f32 {
        t.procs[&c.0.id()].cpu_percent
    }

    #[test]
    fn sampler_converts_mach_ticks_to_process_cpu_time() {
        fn cpu_us() -> u64 {
            // SAFETY: rusage is plain data and getrusage writes into it.
            let mut ru: libc::rusage = unsafe { std::mem::zeroed() };
            assert_eq!(unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut ru) }, 0);
            let us = |t: libc::timeval| t.tv_sec as u64 * 1_000_000 + t.tv_usec as u64;
            us(ru.ru_utime) + us(ru.ru_stime)
        }

        let s = Sampler::new();
        // Accrue at least 10 ms of CPU so 100 µs of tolerance is at most 1%.
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        let mut before = cpu_us();
        while before < 10_000 {
            assert!(Instant::now() < deadline, "only {before} µs of process CPU");
            before = cpu_us();
        }

        // Bracket the Mach reading because other tests share this process.
        let (ticks, _) = rusage(std::process::id()).unwrap();
        let after = cpu_us();
        let (ns, _) = s.cpu_usage(ticks, None, None);
        let us = ns / 1_000;
        assert!(
            (before - 100..=after + 100).contains(&us),
            "sampler read {us} µs, getrusage reported {before} to {after} µs"
        );
    }

    #[test]
    fn cpu_percent_is_relative_to_one_core() {
        let mut s = Sampler::new();
        s.ns_per_tick = 125.0 / 3.0;
        // From a 250 ms baseline, 750 ms total means one core for 500 ms.
        let prev = Some(250_000_000.0);
        let wall = Some(500_000_000.0);
        assert_eq!(s.cpu_usage(18_000_000.0, prev, wall), (750_000_000, 100.0));
        assert_eq!(s.cpu_usage(9_000_000.0, prev, wall), (375_000_000, 25.0));
    }

    #[test]
    fn busy_child_accumulates_cpu_between_samples() {
        let mut c = Child::busy();
        let mut s = Sampler::new();
        assert_eq!(cpu_of(&s.sample(), &c), 0.0);
        c.wait_for_work();
        let cpu = cpu_of(&s.sample(), &c);
        assert!(cpu > 0.0 && cpu <= 140.0, "yes read {cpu}%");
    }

    #[test]
    fn known_child_counts_only_cpu_since_the_last_sample() {
        let mut c = Child::busy();
        c.wait_for_work();
        let pid = c.0.id();
        let key = (pid, bsd_info(pid).unwrap().1);

        let mut s = Sampler::new();
        // Use whole nanoseconds per tick so an unchanged counter gives exactly zero.
        let ns_per_tick = 2.0;
        s.ns_per_tick = ns_per_tick;
        let total_ns = || (rusage(pid).unwrap().0 * ns_per_tick) as u64;
        let mut sample = || {
            let before = total_ns();
            let cpu = s.sample().procs[&pid].cpu_percent;
            let after = total_ns();
            let total = s.prev_cpu_ns[&key];
            assert!(
                (before..=after).contains(&total),
                "saved {total} ns, expected {before}..={after}"
            );
            (s.prev_at.unwrap(), total, cpu)
        };

        let (mut start, baseline, _) = sample();
        assert!(baseline > 0);

        c.wait_for_work();
        // Stop draining the pipe. Allow yes to finish filling it before
        // requiring an interval with no new CPU.
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        let mut prev = baseline;
        loop {
            let (now, total, cpu) = sample();
            assert!(total > baseline);
            let wall_ns = (now - start).as_nanos() as f64;
            assert_eq!(cpu, ((total - prev) as f64 / wall_ns * 100.0) as f32);
            if total == prev {
                break;
            }
            assert!(Instant::now() < deadline, "yes never became idle");
            start = now;
            prev = total;
        }
    }

    #[test]
    fn child_started_between_samples_counts_its_cpu() {
        let mut s = Sampler::new();
        s.sample();
        let mut c = Child::busy();
        c.wait_for_work();
        let cpu = cpu_of(&s.sample(), &c);
        assert!(cpu > 0.0 && cpu <= 140.0, "new yes read {cpu}%");
    }

    #[test]
    fn idle_child_reads_zero_not_stale() {
        let c = Child(
            std::process::Command::new("/bin/sleep")
                .arg("30")
                .spawn()
                .unwrap(),
        );
        // Let exec and dyld finish first: their few milliseconds of CPU would otherwise land
        // in the first window and read about 1% on a busy CI runner.
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut s = Sampler::new();
        s.sample();
        for window in 1..=3 {
            std::thread::sleep(std::time::Duration::from_millis(300));
            let cpu = cpu_of(&s.sample(), &c);
            assert!(cpu < 1.0, "sleep read {cpu}% in window {window}");
        }
    }

    #[test]
    fn roots_of_maps_each_descendant_to_its_nearest_root() {
        // 10 root, 11 child, 12 grandchild; 20 is a nested root under 11, 21 its child; 30 unrelated.
        let t = table(
            &[
                (10, p(Some(1), 100, 0., 0)),
                (11, p(Some(10), 101, 0., 0)),
                (12, p(Some(11), 102, 0., 0)),
                (20, p(Some(11), 103, 0., 0)),
                (21, p(Some(20), 104, 0., 0)),
                (30, p(Some(1), 105, 0., 0)),
            ],
            true,
        );
        let m = roots_of(&t, &[id(10, 100), id(20, 103)]);
        assert_eq!(m.get(&11), Some(&10));
        assert_eq!(m.get(&12), Some(&10));
        assert_eq!(m.get(&20), Some(&20));
        assert_eq!(m.get(&21), Some(&20));
        assert_eq!(m.get(&30), None);
        // A root whose start time no longer matches is not a root.
        assert!(roots_of(&t, &[id(10, 999)]).is_empty());
    }

    #[test]
    fn details_and_signal_check_the_start_time() {
        let mut child = Child(
            std::process::Command::new("sleep")
                .arg("30")
                .spawn()
                .unwrap(),
        );
        let pid = child.0.id();
        let start = bsd(pid).unwrap().pbi_start_tvsec;
        assert_eq!(details(id(pid, start)).unwrap().name, "sleep");
        assert!(details(id(pid, start + 5)).is_none());
        assert!(
            !signal(id(pid, start + 5), Signal::Term).unwrap(),
            "reused PID is never signalled"
        );
        assert!(signal(id(pid, start), Signal::Term).unwrap());
        child.0.wait().unwrap();
        assert!(!signal(id(pid, start), Signal::Kill).unwrap());
    }

    #[test]
    fn signal_never_targets_a_process_group() {
        assert!(!signal(id(0, 0), Signal::Term).unwrap());
        assert!(!signal(id(u32::MAX, 0), Signal::Term).unwrap());
    }

    #[test]
    fn memory_readings_are_available() {
        assert!(memory_pressure().is_some());
        assert!(swap_used_bytes().is_some());
        assert!(swap_total_bytes().is_some());
    }
}
