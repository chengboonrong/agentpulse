//! Manual clean-up beyond processes: disk caches, stale git worktrees, and this
//! Mac's swap, simulators and virtual machines. Every function here blocks; the
//! window runs them on GPUI's background executor, never on the UI or
//! collector thread.
//!
//! The rules every action here keeps:
//! - Nothing runs until the user clicks Check, and Check changes nothing.
//! - Nothing changes without the confirmed second click.
//! - git never gets `--force`, the main worktree is never removed, and no
//!   branch is deleted.
//! - A worktree is removed only when no live session is in its repo, it holds
//!   no other worktree, `git status --porcelain` and `git rev-list HEAD --not
//!   --remotes` are both empty, and its ignored files are all build output;
//!   its identity, eligibility and process occupancy are checked again before removal.
//! - VMs and emulators are reported, never stopped: ending one can corrupt its disk.

use std::cell::LazyCell;
use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use agentpulse_process::Pressure;

/// Age alone requires both the commit and the checkout's HEAD activity to be older.
const STALE_DAYS: i64 = 14;

/// A tool's path. A GUI app doesn't get the shell's PATH, so these folders are
/// searched in order.
pub fn tool(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    [PathBuf::from("/opt/homebrew/bin"), "/usr/local/bin".into()]
        .into_iter()
        .chain(
            home.iter()
                .flat_map(|h| [h.join(".local/bin"), h.join(".cargo/bin")]),
        )
        .chain(["/usr/bin".into()])
        .map(|d| d.join(name))
        .find(|p| p.is_file())
        .filter(|p| !SHIMS.iter().any(|s| p == Path::new(s)) || command_line_tools())
}

/// Stubs that open the Command Line Tools installer when those aren't installed.
const SHIMS: [&str; 2] = ["/usr/bin/git", "/usr/bin/xcrun"];

fn command_line_tools() -> bool {
    Command::new("/usr/bin/xcode-select")
        .arg("-p")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// `bin` with PATH set to its own folder and then the system's, so `npm` finds `node`.
fn command(bin: &Path) -> Command {
    let dir = bin.parent().unwrap_or(Path::new("/"));
    let mut c = Command::new(bin);
    c.env(
        "PATH",
        format!("{}:/usr/bin:/bin:/usr/sbin:/sbin", dir.display()),
    )
    .stdin(Stdio::null());
    c
}

/// Stdout on success, else the exit status and the last line of stderr.
fn output(c: &mut Command) -> Result<String, String> {
    let out = c.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(failure(
            out.status.code(),
            &String::from_utf8_lossy(&out.stderr),
        ))
    }
}

fn run(bin: &Path, args: &[&str]) -> Result<String, String> {
    output(command(bin).args(args))
}

/// `git -C <dir> <args>`.
fn git(bin: &Path, dir: &Path, args: &[&str]) -> Result<String, String> {
    output(command(bin).arg("-C").arg(dir).args(args))
}

/// "Exit 1 · <last line of stderr>".
fn failure(code: Option<i32>, stderr: &str) -> String {
    let status = code.map_or_else(
        || rust_i18n::t!("cleanup.signal").into(),
        |c| rust_i18n::t!("cleanup.exit", code = c).to_string(),
    );
    match stderr.lines().map(str::trim).rfind(|l| !l.is_empty()) {
        Some(line) => format!("{status} · {line}"),
        None => status,
    }
}

/// Bytes allocated under `dir`, from `du -sk`; 0 when it's missing.
pub fn size(dir: &Path) -> u64 {
    if !dir.exists() {
        return 0;
    }
    // du exits non-zero on an unreadable entry but still prints the total.
    Command::new("/usr/bin/du")
        .arg("-sk")
        .arg(dir)
        .stdin(Stdio::null())
        .output()
        .ok()
        .and_then(|o| parse_du(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or(0)
}

/// `du -sk` prints kilobytes, then a tab and the path.
pub fn parse_du(out: &str) -> Option<u64> {
    let kb: u64 = out.split_whitespace().next()?.parse().ok()?;
    Some(kb * 1024)
}

// Disk caches.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cache {
    Brew,
    /// `brew autoremove`: formulae installed only as dependencies of removed ones.
    BrewFormulae,
    Uv,
    Npm,
}

impl Cache {
    const ALL: [Cache; 4] = [Cache::Brew, Cache::BrewFormulae, Cache::Uv, Cache::Npm];

    pub fn name(self) -> String {
        match self {
            Cache::Brew => "Homebrew".into(),
            Cache::BrewFormulae => rust_i18n::t!("cleanup.unused_formulae").to_string(),
            Cache::Uv => "uv".into(),
            Cache::Npm => "npm".into(),
        }
    }

    fn tool(self) -> &'static str {
        match self {
            Cache::Brew | Cache::BrewFormulae => "brew",
            Cache::Uv => "uv",
            Cache::Npm => "npm",
        }
    }

    fn clean_args(self) -> &'static [&'static str] {
        match self {
            Cache::Brew => &["cleanup"],
            Cache::BrewFormulae => &["autoremove"],
            Cache::Uv => &["cache", "prune"],
            // npm refuses to clean its cache without its own --force; this is not git's.
            Cache::Npm => &["cache", "clean", "--force"],
        }
    }

    /// The folder to size; None for the formulae, which have no size.
    fn dir(self, bin: &Path) -> Result<Option<PathBuf>, String> {
        let line = |args: &[&str]| run(bin, args).map(|o| PathBuf::from(o.trim()));
        Ok(match self {
            Cache::Brew => Some(line(&["--cache"])?),
            Cache::BrewFormulae => None,
            Cache::Uv => Some(line(&["cache", "dir"])?),
            Cache::Npm => Some(line(&["config", "get", "cache"])?.join("_cacache")),
        })
    }
}

#[derive(Debug)]
pub struct CacheRow {
    pub cache: Cache,
    pub dir: Option<PathBuf>,
    pub bytes: u64,
    /// What `brew autoremove` would remove.
    pub formulae: Vec<String>,
    /// The failed command's status and stderr.
    pub error: Option<String>,
}

/// Each cache whose tool is installed, with its size. Changes nothing.
pub fn check_caches() -> Vec<CacheRow> {
    Cache::ALL
        .into_iter()
        .filter_map(|c| Some(check_cache(c, &tool(c.tool())?)))
        .filter(|r| r.cache != Cache::BrewFormulae || !r.formulae.is_empty() || r.error.is_some())
        .collect()
}

fn check_cache(cache: Cache, bin: &Path) -> CacheRow {
    let mut row = CacheRow {
        cache,
        dir: None,
        bytes: 0,
        formulae: Vec::new(),
        error: None,
    };
    let found = match cache {
        Cache::BrewFormulae => {
            run(bin, &["autoremove", "-n"]).map(|o| row.formulae = parse_autoremove(&o))
        }
        _ => cache.dir(bin).map(|d| {
            row.bytes = d.as_deref().map_or(0, size);
            row.dir = d;
        }),
    };
    row.error = found.err();
    row
}

/// `brew autoremove -n`: a "==> Would autoremove …" line, then one formula per line.
pub fn parse_autoremove(out: &str) -> Vec<String> {
    out.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("==>"))
        .map(String::from)
        .collect()
}

/// Bytes freed: the folder's size before minus after.
fn clean_cache(cache: Cache) -> Result<u64, String> {
    let bin = tool(cache.tool())
        .ok_or_else(|| rust_i18n::t!("cleanup.not_found", name = cache.tool()).to_string())?;
    let dir = cache.dir(&bin)?;
    let before = dir.as_deref().map_or(0, size);
    // A running `uvx` tool holds uv's cache lock, and uv waits 300 s for it by default.
    output(
        command(&bin)
            .args(cache.clean_args())
            .env("UV_LOCK_TIMEOUT", "10"),
    )?;
    Ok(before.saturating_sub(dir.as_deref().map_or(0, size)))
}

// Worktrees.

/// Ignored files under these names are build output that can be made again, so
/// `git worktree remove` (which deletes ignored files without `--force`) may take them.
const REBUILDABLE: [&str; 12] = [
    "target",
    "node_modules",
    "build",
    "dist",
    ".gradle",
    ".next",
    ".turbo",
    "__pycache__",
    ".venv",
    "venv",
    "DerivedData",
    ".build",
];

/// The real path, so symlinks and `/tmp` vs `/private/tmp` compare equal; the
/// path itself when it can't be resolved.
fn real(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// One entry of `git worktree list --porcelain -z`.
#[derive(Debug, Default, PartialEq)]
pub struct Worktree {
    pub path: PathBuf,
    pub head: String,
    /// Without `refs/heads/`.
    pub branch: Option<String>,
    pub detached: bool,
    pub locked: bool,
    /// Its folder is gone.
    pub prunable: bool,
}

/// The linked checkout reviewed during Check. Git can reuse its path, branch,
/// HEAD and administrative directory after recreating it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WorktreeIdentity {
    head: String,
    branch: Option<String>,
    detached: bool,
    device: u64,
    inode: u64,
    created: Option<SystemTime>,
    changed: (i64, i64),
}

impl Worktree {
    fn label(&self) -> String {
        match &self.branch {
            Some(b) if !self.detached => b.clone(),
            _ => rust_i18n::t!(
                "cleanup.detached",
                head = &self.head[..self.head.len().min(7)]
            )
            .to_string(),
        }
    }

    fn identity(&self) -> Option<WorktreeIdentity> {
        let marker = std::fs::symlink_metadata(self.path.join(".git")).ok()?;
        marker.is_file().then(|| WorktreeIdentity {
            head: self.head.clone(),
            branch: self.branch.clone(),
            detached: self.detached,
            device: marker.dev(),
            inode: marker.ino(),
            created: marker.created().ok(),
            changed: (marker.ctime(), marker.ctime_nsec()),
        })
    }
}

/// Fields are NUL-separated and an empty field ends an entry; the first entry
/// is the main worktree.
pub fn parse_worktrees(porcelain_z: &str) -> Vec<Worktree> {
    let mut list: Vec<Worktree> = Vec::new();
    for field in porcelain_z.split('\0').filter(|f| !f.is_empty()) {
        let (key, value) = field.split_once(' ').unwrap_or((field, ""));
        if key == "worktree" {
            list.push(Worktree {
                path: value.into(),
                ..Worktree::default()
            });
            continue;
        }
        let Some(w) = list.last_mut() else { continue };
        match key {
            "HEAD" => w.head = value.into(),
            "branch" => w.branch = Some(value.strip_prefix("refs/heads/").unwrap_or(value).into()),
            "detached" => w.detached = true,
            "locked" => w.locked = true,
            "prunable" => w.prunable = true,
            _ => {}
        }
    }
    list
}

fn list_worktrees(bin: &Path, repo: &Path) -> Option<Vec<Worktree>> {
    let out = git(bin, repo, &["worktree", "list", "--porcelain", "-z"]).ok()?;
    Some(parse_worktrees(&out))
}

/// The paths of `git status --porcelain -z --ignored` entries (`!! path`) that
/// aren't under a [`REBUILDABLE`] folder.
pub fn unrebuildable(status_z: &str) -> Vec<String> {
    status_z
        .split('\0')
        .filter_map(|e| e.strip_prefix("!! "))
        .filter(|p| {
            !Path::new(p).components().any(|c| {
                c.as_os_str()
                    .to_str()
                    .is_some_and(|c| REBUILDABLE.contains(&c))
            })
        })
        .map(String::from)
        .collect()
}

/// What decides whether Remove is offered.
#[derive(Debug, Default)]
pub struct Safety {
    /// Another worktree's folder is inside this one.
    pub nested: bool,
    /// `git status --porcelain` printed something (untracked files included), or failed.
    pub dirty: bool,
    /// `git rev-list HEAD --not --remotes`; None when that failed.
    pub unpushed: Option<usize>,
    /// Ignored files that aren't build output; None when that check failed.
    pub ignored: Option<Vec<String>>,
}

impl Safety {
    /// Why the worktree can't be removed safely, if it can't.
    fn blocker(&self) -> Option<String> {
        if self.nested {
            return Some(rust_i18n::t!("cleanup.nested").into());
        }
        if self.dirty {
            return Some(rust_i18n::t!("cleanup.dirty").into());
        }
        match self.unpushed {
            Some(0) => {}
            Some(n) => {
                return Some(
                    rust_i18n::t!(
                        if n == 1 {
                            "cleanup.not_pushed_one"
                        } else {
                            "cleanup.not_pushed_other"
                        },
                        n = n
                    )
                    .to_string(),
                );
            }
            None => return Some(rust_i18n::t!("cleanup.cannot_check_pushed").into()),
        }
        match self.ignored.as_deref() {
            Some([]) => None,
            Some(files) => {
                let more = if files.len() > 3 { ", …" } else { "" };
                Some(
                    rust_i18n::t!(
                        "cleanup.ignored",
                        files = files[..files.len().min(3)].join(", "),
                        more = more
                    )
                    .to_string(),
                )
            }
            None => Some(rust_i18n::t!("cleanup.cannot_check_ignored").into()),
        }
    }
}

/// Reads [`Safety`] for the worktree at `path`; `others` are the repo's other worktrees.
fn holds_worktree<'a>(at: &Path, paths: impl Iterator<Item = &'a Path>) -> bool {
    paths
        .map(real)
        .any(|other| other != at && other.starts_with(at))
}

fn safety(bin: &Path, path: &Path, others: &[&Path]) -> Safety {
    let status = |args: &[&str]| {
        git(
            bin,
            path,
            &[&["status", "--porcelain", "-z"][..], args].concat(),
        )
    };
    Safety {
        nested: holds_worktree(&real(path), others.iter().copied()),
        // Explicit flags: repo config such as status.showUntrackedFiles=no would hide files.
        dirty: status(&["--untracked-files=all", "--ignore-submodules=none"])
            .map_or(true, |o| !o.is_empty()),
        unpushed: git(
            bin,
            path,
            &["rev-list", "--count", "HEAD", "--not", "--remotes"],
        )
        .ok()
        .and_then(|o| o.trim().parse().ok()),
        // Traditional mode with normal untracked files: a wholly ignored folder is one `!! dir/`.
        ignored: status(&["--ignored=traditional", "--untracked-files=normal"])
            .ok()
            .map(|o| unrebuildable(&o)),
    }
}

/// What decides whether a worktree is listed as stale.
#[derive(Debug, Default)]
pub struct Facts {
    pub locked: bool,
    /// Its branch, without `refs/heads/`.
    pub branch: Option<String>,
    /// `origin/HEAD`'s branch, else `main`, else `master`.
    pub default: Option<String>,
    /// HEAD is an ancestor of the default branch.
    pub ancestor: bool,
    /// HEAD is the default branch's tip.
    pub at_default_tip: bool,
    /// Since the later of the commit and HEAD reflog entry. Zero if unknown.
    pub age_days: i64,
    pub safety: Safety,
}

impl Facts {
    /// The default branch this worktree's work was merged into. Not a checkout
    /// of the default branch itself, nor one sitting at its tip: those hold no
    /// finished work, only the age rule applies to them.
    fn merged_into(&self) -> Option<&str> {
        let d = self.default.as_deref()?;
        let on_default = self.branch.as_deref() == Some(d.strip_prefix("origin/").unwrap_or(d));
        (self.ancestor && !on_default && !self.at_default_tip).then_some(d)
    }
}

#[derive(Debug, PartialEq)]
pub enum Verdict {
    /// In use or recent: not listed.
    Keep,
    /// Listed with why it's stale; `blocker` says why Remove isn't offered.
    Stale {
        why: String,
        blocker: Option<String>,
    },
}

pub fn verdict(f: &Facts) -> Verdict {
    if f.locked {
        return Verdict::Keep;
    }
    let why = match f.merged_into() {
        Some(b) => rust_i18n::t!("cleanup.merged", branch = b).to_string(),
        None if f.age_days > STALE_DAYS => {
            rust_i18n::t!("cleanup.last_activity", days = f.age_days).to_string()
        }
        None => return Verdict::Keep,
    };
    Verdict::Stale {
        why,
        blocker: f.safety.blocker(),
    }
}

/// `origin/HEAD`'s branch, else `main`, else `master`.
fn default_branch(bin: &Path, repo: &Path) -> Option<String> {
    if let Ok(o) = git(bin, repo, &["rev-parse", "--abbrev-ref", "origin/HEAD"]) {
        return Some(o.trim().into());
    }
    ["main", "master"]
        .into_iter()
        .find(|b| {
            git(
                bin,
                repo,
                &[
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("refs/heads/{b}"),
                ],
            )
            .is_ok()
        })
        .map(String::from)
}

/// With --date=unix, %gD is HEAD@{seconds}. Unknown activity never qualifies by age.
fn inactive_days(bin: &Path, w: &Worktree, now_s: i64) -> Option<i64> {
    // Avoid falling back to the branch log for a missing (exists) or empty (@{now}) HEAD log.
    git(bin, &w.path, &["reflog", "exists", "HEAD"]).ok()?;
    let entry = git(
        bin,
        &w.path,
        &[
            "reflog",
            "show",
            "-1",
            "--date=unix",
            "--format=%H %ct %gD",
            "HEAD@{now}",
        ],
    )
    .ok()?;
    let (head, dates) = entry.trim().split_once(' ')?;
    if head != w.head {
        return None;
    }
    let (commit, activity) = dates.split_once(" HEAD@{")?;
    let commit = commit.parse::<i64>().ok()?;
    let activity = activity.strip_suffix('}')?.parse().ok()?;
    Some(now_s.saturating_sub(commit.max(activity)) / 86_400)
}

fn facts(bin: &Path, w: &Worktree, default: Option<&str>, others: &[&Path], now_s: i64) -> Facts {
    let at = &w.path;
    let rev = |r: &str| {
        git(bin, at, &["rev-parse", r])
            .ok()
            .map(|o| o.trim().to_owned())
    };
    Facts {
        locked: w.locked,
        branch: w.branch.clone().filter(|_| !w.detached),
        default: default.map(String::from),
        ancestor: default
            .is_some_and(|d| git(bin, at, &["merge-base", "--is-ancestor", "HEAD", d]).is_ok()),
        at_default_tip: default.is_some_and(|d| rev("HEAD").is_some_and(|h| rev(d) == Some(h))),
        age_days: inactive_days(bin, w, now_s).unwrap_or(0),
        safety: safety(bin, at, others),
    }
}

/// The repo's shared git folder, resolved, for telling which repo a path is in.
fn common_dir(bin: &Path, path: &Path) -> Option<PathBuf> {
    let out = git(
        bin,
        path,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .ok()?;
    Some(real(Path::new(out.trim())))
}

/// The repos live sessions are in. A session's project is its first folder, so
/// an agent that moved into a worktree still shows the repo's root: the whole
/// repo counts as in use.
fn live_repos(bin: &Path, live: &[String]) -> HashSet<PathBuf> {
    live.iter()
        .filter_map(|p| common_dir(bin, Path::new(p)))
        .collect()
}

fn working_directories() -> HashSet<PathBuf> {
    // SAFETY: getuid has no preconditions and cannot fail.
    let uid = unsafe { libc::getuid() };
    agentpulse_process::processes_where(|_| true)
        .into_iter()
        .filter(|&p| agentpulse_process::details(p).is_some_and(|d| d.uid == uid))
        .filter_map(agentpulse_process::cwd)
        .map(|dir| real(Path::new(&dir)))
        .collect()
}

fn cwd_blocker(path: &Path, dirs: &HashSet<PathBuf>) -> Option<String> {
    if dirs.is_empty() {
        return Some(rust_i18n::t!("cleanup.cannot_check_processes").into());
    }
    let at = real(path);
    dirs.iter()
        .any(|dir| dir.starts_with(&at))
        .then(|| rust_i18n::t!("cleanup.worktree_busy").into())
}

#[derive(Debug)]
pub struct Repo {
    /// The main worktree, which is never offered for removal.
    pub main: PathBuf,
    /// Worktrees whose folder is gone.
    pub prunable: usize,
    pub stale: Vec<Stale>,
}

#[derive(Debug)]
pub struct Stale {
    pub path: PathBuf,
    /// The branch, or where it's detached.
    pub name: String,
    pub why: String,
    pub bytes: u64,
    pub blocker: Option<String>,
    pub remove: Option<Action>,
}

/// Repos of `projects` (every session's project in the snapshot) with a stale
/// or prunable worktree. In a repo with a live session (`live`), no worktree
/// is stale. Changes nothing.
pub fn check_worktrees(projects: &[String], live: &[String]) -> Vec<Repo> {
    let Some(bin) = tool("git") else {
        return Vec::new();
    };
    let live = live_repos(&bin, live);
    let dirs: LazyCell<_> = LazyCell::new(working_directories);
    let now_s = chrono::Utc::now().timestamp();
    let mut seen = HashSet::new();
    projects
        .iter()
        .map(Path::new)
        .filter_map(|p| {
            let common = common_dir(&bin, p)?;
            seen.insert(common.clone())
                .then(|| repo(&bin, p, live.contains(&common), now_s, &dirs))
                .flatten()
        })
        .filter(|r| r.prunable > 0 || !r.stale.is_empty())
        .collect()
}

fn repo(
    bin: &Path,
    any: &Path,
    live: bool,
    now_s: i64,
    dirs: &LazyCell<HashSet<PathBuf>>,
) -> Option<Repo> {
    let list = list_worktrees(bin, any)?;
    let (main, rest) = list.split_first()?;
    let default = default_branch(bin, &main.path);
    let paths: Vec<&Path> = list.iter().map(|w| w.path.as_path()).collect();
    let stale = rest
        .iter()
        .filter(|w| !live && !w.prunable)
        .filter_map(|w| {
            let identity = w.identity();
            let Verdict::Stale { why, mut blocker } =
                verdict(&facts(bin, w, default.as_deref(), &paths, now_s))
            else {
                return None;
            };
            let remove = match (blocker.is_none(), identity) {
                (true, Some(identity)) => {
                    blocker = cwd_blocker(&w.path, dirs);
                    blocker.is_none().then(|| Action::Remove {
                        main: main.path.clone(),
                        path: w.path.clone(),
                        identity,
                    })
                }
                (true, None) => {
                    blocker = Some(worktree_changed());
                    None
                }
                (false, _) => None,
            };
            Some(Stale {
                path: w.path.clone(),
                name: w.label(),
                why,
                bytes: size(&w.path),
                blocker,
                remove,
            })
        })
        .collect();
    Some(Repo {
        main: main.path.clone(),
        prunable: rest.iter().filter(|w| w.prunable).count(),
        stale,
    })
}

fn worktree_changed() -> String {
    rust_i18n::t!("cleanup.worktree_changed").into()
}

fn checked_worktree<'a>(
    list: &'a [Worktree],
    main: &Path,
    path: &Path,
    identity: &WorktreeIdentity,
) -> Option<&'a Worktree> {
    let (primary, linked) = list.split_first()?;
    if primary.path != main || primary.path == path {
        return None;
    }
    linked.iter().find(|w| {
        w.path == path && !w.prunable && !w.locked && w.identity().as_ref() == Some(identity)
    })
}

/// Removes a linked worktree after checking again everything Check checked:
/// a commit, a file or an agent may have appeared since. Ok is the bytes freed.
fn remove(
    bin: &Path,
    main: &Path,
    path: &Path,
    identity: &WorktreeIdentity,
    live: &[String],
) -> Result<u64, String> {
    let list = list_worktrees(bin, main).ok_or(rust_i18n::t!("cleanup.cannot_list"))?;
    let at = real(path);
    if list.first().is_none_or(|m| real(&m.path) == at) || real(main) == at {
        return Err(rust_i18n::t!("cleanup.main_stays").into());
    }
    let worktree = checked_worktree(&list, main, path, identity).ok_or_else(worktree_changed)?;
    let common = common_dir(bin, main).ok_or(rust_i18n::t!("cleanup.cannot_find_repo"))?;
    if live_repos(bin, live).contains(&common) {
        return Err(rust_i18n::t!("cleanup.repo_busy").into());
    }
    let paths: Vec<&Path> = list.iter().map(|w| w.path.as_path()).collect();
    let before = size(path);
    let default = default_branch(bin, main);
    match verdict(&facts(
        bin,
        worktree,
        default.as_deref(),
        &paths,
        chrono::Utc::now().timestamp(),
    )) {
        Verdict::Keep => {
            return Err(rust_i18n::t!("cleanup.cannot_confirm_inactive", days = STALE_DAYS).into());
        }
        Verdict::Stale {
            blocker: Some(why), ..
        } => return Err(why),
        Verdict::Stale { blocker: None, .. } => {}
    }
    if let Some(why) = cwd_blocker(path, &working_directories()) {
        return Err(why);
    }
    let current = list_worktrees(bin, main).ok_or_else(worktree_changed)?;
    if holds_worktree(&at, current.iter().map(|w| w.path.as_path())) {
        return Err(rust_i18n::t!("cleanup.nested").into());
    }
    checked_worktree(&current, main, path, identity).ok_or_else(worktree_changed)?;
    // Git still checks for uncommitted work, and the branch stays.
    output(
        command(bin)
            .arg("-C")
            .arg(main)
            .args(["worktree", "remove"])
            .arg(path),
    )?;
    Ok(before.saturating_sub(size(path)))
}

// This Mac.

#[derive(Debug, Default, PartialEq)]
pub struct Simulators {
    pub booted: usize,
    pub unavailable: usize,
    /// The unavailable ones' data folders.
    pub unavailable_bytes: u64,
}

/// Counts from `xcrun simctl list devices -j`.
pub fn parse_simctl(json: &str) -> Option<Simulators> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let mut s = Simulators::default();
    for d in v
        .get("devices")?
        .as_object()?
        .values()
        .filter_map(|r| r.as_array())
        .flatten()
    {
        if d["state"] == "Booted" {
            s.booted += 1;
        }
        if d["isAvailable"] == false {
            s.unavailable += 1;
            s.unavailable_bytes += d["dataPathSize"].as_u64().unwrap_or(0);
        }
    }
    Some(s)
}

/// None without `xcrun`, or when simctl fails.
fn simulators() -> Option<Simulators> {
    parse_simctl(&run(&tool("xcrun")?, &["simctl", "list", "devices", "-j"]).ok()?)
}

/// The product a VM or emulator process belongs to, from `ps`'s executable path.
pub fn vm_product(comm: &str) -> Option<&'static str> {
    let name = comm.rsplit('/').next().unwrap_or(comm);
    Some(match name {
        // The Android SDK's emulator runs its own qemu-system-* from emulator/qemu/.
        _ if name.starts_with("qemu-system-") && comm.contains("/emulator/") => "Android emulator",
        _ if name.starts_with("qemu-system-") => "QEMU",
        "emulator" => "Android emulator",
        _ if name.starts_with("com.docker.") => "Docker",
        _ if comm.contains("/OrbStack.app/") || name == "OrbStack" => "OrbStack",
        "colima" => "Colima",
        "limactl" => "Lima",
        "QEMULauncher" => "UTM",
        "prl_vm_app" => "Parallels",
        "com.apple.Virtualization.VirtualMachine" => "Apple Virtualization",
        _ => return None,
    })
}

/// `ps -axo rss=,comm=` lines grouped by product, resident bytes summed, largest first.
pub fn parse_vms(ps: &str) -> Vec<(&'static str, u64)> {
    let mut groups: Vec<(&'static str, u64)> = Vec::new();
    for line in ps.lines() {
        let Some((rss, comm)) = line.trim_start().split_once(' ') else {
            continue;
        };
        let (Ok(kb), Some(product)) = (rss.parse::<u64>(), vm_product(comm.trim())) else {
            continue;
        };
        match groups.iter_mut().find(|g| g.0 == product) {
            Some(g) => g.1 += kb * 1024,
            None => groups.push((product, kb * 1024)),
        }
    }
    groups.sort_by_key(|g| std::cmp::Reverse(g.1));
    groups
}

#[derive(Debug)]
pub struct Mac {
    pub swap_used: Option<u64>,
    pub swap_total: Option<u64>,
    pub pressure: Option<Pressure>,
    /// None without `xcrun`.
    pub simulators: Option<Simulators>,
    /// Report only.
    pub vms: Vec<(&'static str, u64)>,
}

/// Swap, memory pressure, simulators and running VMs. Changes nothing.
pub fn check_mac() -> Mac {
    let ps = output(
        Command::new("/bin/ps")
            .args(["-axo", "rss=,comm="])
            .stdin(Stdio::null()),
    );
    Mac {
        swap_used: agentpulse_process::swap_used_bytes(),
        swap_total: agentpulse_process::swap_total_bytes(),
        pressure: agentpulse_process::memory_pressure(),
        simulators: simulators(),
        vms: ps.map(|o| parse_vms(&o)).unwrap_or_default(),
    }
}

// Actions.

/// Something a confirmed second click changes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Action {
    Clean(Cache),
    /// `git worktree prune` in the repo whose main worktree this is.
    Prune(PathBuf),
    Remove {
        main: PathBuf,
        path: PathBuf,
        identity: WorktreeIdentity,
    },
    ShutDownSimulators,
    DeleteUnavailableSimulators,
}

/// Runs a confirmed action. Ok is the bytes it freed, size before minus after.
/// `live` are live sessions' projects as the window sees them now.
pub fn act(a: &Action, live: &[String]) -> Result<u64, String> {
    let need = |name: &str| {
        tool(name).ok_or_else(|| rust_i18n::t!("cleanup.not_found", name = name).to_string())
    };
    match a {
        Action::Clean(c) => clean_cache(*c),
        Action::Prune(main) => git(&need("git")?, main, &["worktree", "prune"]).map(|_| 0),
        Action::Remove {
            main,
            path,
            identity,
        } => remove(&need("git")?, main, path, identity, live),
        Action::ShutDownSimulators => {
            run(&need("xcrun")?, &["simctl", "shutdown", "all"]).map(|_| 0)
        }
        Action::DeleteUnavailableSimulators => {
            let before = simulators().map_or(0, |s| s.unavailable_bytes);
            run(&need("xcrun")?, &["simctl", "delete", "unavailable"])?;
            Ok(before.saturating_sub(simulators().map_or(0, |s| s.unavailable_bytes)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestWorktree {
        git: PathBuf,
        root: PathBuf,
        main: PathBuf,
        linked: PathBuf,
    }

    impl TestWorktree {
        fn new() -> Self {
            let root = std::env::temp_dir().join(format!(
                "agentpulse-worktree-{}-{}",
                std::process::id(),
                chrono::Utc::now().timestamp_nanos_opt().unwrap(),
            ));
            let git = tool("git").expect("git for worktree regression test");
            std::fs::create_dir(&root).unwrap();
            let worktree = Self {
                git,
                main: root.join("main"),
                linked: root.join("finished"),
                root,
            };
            std::fs::create_dir(&worktree.main).unwrap();
            worktree.git(&["init", "-b", "main"]);
            worktree.git(&["config", "user.name", "Worktree Test"]);
            worktree.git(&["config", "user.email", "worktree@example.invalid"]);
            worktree.git(&["config", "commit.gpgSign", "false"]);
            worktree.git(&["config", "core.logAllRefUpdates", "true"]);
            worktree.git(&["config", "core.hooksPath", "/dev/null"]);
            worktree.git(&["commit", "--allow-empty", "-m", "Finished work"]);
            worktree.git(&["branch", "finished"]);
            worktree.git(&["commit", "--allow-empty", "-m", "Later main commit"]);
            worktree.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
            worktree.git(&[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/main",
            ]);
            worktree.git(&[
                "worktree",
                "add",
                worktree.linked.to_str().unwrap(),
                "finished",
            ]);
            worktree
        }

        fn git(&self, args: &[&str]) -> String {
            git(&self.git, &self.main, args).unwrap()
        }

        fn scan(&self) -> Vec<Stale> {
            check_worktrees(&[self.main.to_str().unwrap().into()], &[])
                .into_iter()
                .flat_map(|r| r.stale)
                .collect()
        }

        fn check(&self) -> Action {
            let rows = self.scan();
            let [row] = rows.as_slice() else {
                panic!("expected one stale worktree")
            };
            assert!(row.blocker.is_none(), "{:?}", row.blocker);
            row.remove.clone().expect("eligible worktree action")
        }
    }

    impl Drop for TestWorktree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn old_unmerged_worktree() -> TestWorktree {
        let w = TestWorktree::new();
        // An unmerged branch with an old, pushed commit and matching old reflog entry.
        output(
            command(&w.git)
                .current_dir(&w.linked)
                .env("GIT_COMMITTER_DATE", "2001-01-01T00:00:00Z")
                .args(["commit", "--allow-empty", "-m", "Old work"]),
        )
        .unwrap();
        w.git(&["update-ref", "refs/remotes/origin/finished", "finished"]);
        w
    }

    #[test]
    fn age_requires_an_old_commit_and_an_old_worktree_reflog() {
        let w = old_unmerged_worktree();
        let action = w.check();
        git(&w.git, &w.linked, &["checkout", "--detach", "finished"]).unwrap();
        git(&w.git, &w.linked, &["checkout", "finished"]).unwrap();
        assert!(w.scan().is_empty());
        assert_eq!(
            act(&action, &[]).unwrap_err(),
            "Couldn't verify more than 14 days of inactivity"
        );
        assert!(w.linked.is_dir());

        git(
            &w.git,
            &w.linked,
            &["reflog", "expire", "--expire=all", "HEAD"],
        )
        .unwrap();
        assert!(w.scan().is_empty());

        let path = w.linked.to_str().unwrap();
        w.git(&["worktree", "remove", path]);
        w.git(&["config", "core.logAllRefUpdates", "false"]);
        w.git(&["worktree", "add", path, "finished"]);
        assert!(w.scan().is_empty());
    }

    #[test]
    fn worktree_cwd_blocks_preview_and_confirmation_but_not_a_similar_sibling() {
        let w = TestWorktree::new();
        let nested = w.linked.join("subdir");
        let sibling = w.root.join("finished-other");
        std::fs::create_dir(&nested).unwrap();
        std::fs::create_dir(&sibling).unwrap();
        let occupy = |dir: &Path| {
            Command::new("/bin/cat")
                .current_dir(dir)
                .stdin(Stdio::piped())
                .spawn()
                .unwrap()
        };
        let mut outside = occupy(&sibling);
        let action = w.check();
        let mut inside = occupy(&nested);
        let rows = w.scan();
        let result = act(&action, &[]);
        // wait closes the child's stdin, which lets cat exit.
        inside.wait().unwrap();
        outside.wait().unwrap();
        assert_eq!(rows.len(), 1);
        assert!(rows[0].remove.is_none());
        assert_eq!(
            rows[0].blocker.as_deref(),
            Some("A process is using this worktree")
        );
        assert_eq!(result.unwrap_err(), "A process is using this worktree");
        assert!(nested.is_dir());
        assert_eq!(w.check(), action);
    }

    #[test]
    fn cwd_check_covers_the_worktree_root_and_an_unavailable_scan() {
        let root = std::env::temp_dir();
        assert_eq!(
            cwd_blocker(&root, &HashSet::from([real(&root)])).as_deref(),
            Some("A process is using this worktree")
        );
        assert_eq!(
            cwd_blocker(&root, &HashSet::new()).as_deref(),
            Some("Couldn't check working directories")
        );
    }

    #[test]
    fn confirmed_remove_keeps_a_recreated_checkout_with_the_same_branch_and_head() {
        let w = TestWorktree::new();
        let action = w.check();
        let path = w.linked.to_str().unwrap();
        w.git(&["worktree", "remove", path]);
        w.git(&["worktree", "add", path, "finished"]);
        assert!(act(&action, &[]).is_err());
        assert!(w.linked.is_dir());
    }

    #[test]
    fn confirmed_remove_keeps_a_checkout_that_is_no_longer_stale() {
        let w = TestWorktree::new();
        let action = w.check();
        w.git(&["update-ref", "refs/remotes/origin/main", "finished"]);
        assert!(act(&action, &[]).is_err());
        assert!(w.linked.is_dir());
    }

    #[test]
    fn confirmed_remove_keeps_a_still_eligible_checkout_with_a_new_head() {
        let w = TestWorktree::new();
        let action = w.check();
        let next = w.git(&["rev-parse", "main"]);
        w.git(&["commit", "--allow-empty", "-m", "New main tip"]);
        w.git(&["update-ref", "refs/remotes/origin/main", "HEAD"]);
        git(&w.git, &w.linked, &["merge", "--ff-only", next.trim()]).unwrap();
        assert_ne!(action, w.check());
        assert!(act(&action, &[]).is_err());
        assert!(w.linked.is_dir());
    }

    #[test]
    fn confirmed_remove_checks_lock_and_uncommitted_files() {
        let w = TestWorktree::new();
        let action = w.check();
        let path = w.linked.to_str().unwrap();
        w.git(&["worktree", "lock", path]);
        assert!(act(&action, &[]).is_err());
        assert!(w.linked.is_dir());
        w.git(&["worktree", "unlock", path]);
        std::fs::write(w.linked.join("local.txt"), "local work").unwrap();
        assert!(act(&action, &[]).is_err());
        assert!(w.linked.join("local.txt").is_file());
    }

    #[test]
    fn confirmed_remove_deletes_an_unchanged_checkout_and_keeps_its_branch() {
        for w in [TestWorktree::new(), old_unmerged_worktree()] {
            let action = w.check();
            assert!(act(&action, &[]).is_ok());
            assert!(!w.linked.exists());
            w.git(&["show-ref", "--verify", "refs/heads/finished"]);
        }
    }

    /// `git worktree list --porcelain -z`: NUL after each field, and one more after each entry.
    const PORCELAIN: &str = concat!(
        "worktree /r/main\0HEAD 1111111111111111111111111111111111111111\0branch refs/heads/main\0\0",
        "worktree /r/feature\0HEAD 2222222222222222222222222222222222222222\0branch refs/heads/feature/x\0\0",
        "worktree /r/detached\0HEAD 3333333333333333333333333333333333333333\0detached\0\0",
        "worktree /r/locked\0HEAD 4444444444444444444444444444444444444444\0branch refs/heads/locked\0",
        "locked busy\non a USB drive\0\0",
        "worktree /r/gone\0HEAD 5555555555555555555555555555555555555555\0branch refs/heads/gone\0",
        "prunable gitdir file points to non-existent location\0\0",
    );

    #[test]
    fn porcelain_parses_each_kind() {
        let w = parse_worktrees(PORCELAIN);
        assert_eq!(w.len(), 5);
        assert_eq!(w[0].path, Path::new("/r/main"));
        assert_eq!(w[0].branch.as_deref(), Some("main"));
        assert_eq!(w[1].branch.as_deref(), Some("feature/x"));
        assert_eq!(w[1].label(), "feature/x");
        assert!(!w[1].detached && !w[1].locked && !w[1].prunable);
        assert!(w[2].detached);
        assert_eq!(w[2].branch, None);
        assert_eq!(w[2].label(), "Detached at 3333333");
        assert!(w[3].locked && !w[3].prunable);
        assert!(w[4].prunable && !w[4].locked);
        assert_eq!(w[4].head, "5555555555555555555555555555555555555555");
    }

    fn safe() -> Safety {
        Safety {
            unpushed: Some(0),
            ignored: Some(Vec::new()),
            ..Safety::default()
        }
    }

    fn clean_merged() -> Facts {
        Facts {
            branch: Some("feature".into()),
            default: Some("origin/main".into()),
            ancestor: true,
            safety: safe(),
            ..Facts::default()
        }
    }

    fn stale(why: &str, blocker: Option<&str>) -> Verdict {
        Verdict::Stale {
            why: why.into(),
            blocker: blocker.map(String::from),
        }
    }

    #[test]
    fn verdict_lists_stale_and_offers_remove_only_when_safe() {
        const MERGED: &str = "Merged into origin/main";
        assert_eq!(verdict(&clean_merged()), stale(MERGED, None));
        let old = Facts {
            ancestor: false,
            age_days: 20,
            ..clean_merged()
        };
        assert_eq!(verdict(&old), stale("Last Git activity 20 days ago", None));

        // Not listed: locked, or unmerged and recent.
        let locked = Facts {
            locked: true,
            ..clean_merged()
        };
        assert_eq!(verdict(&locked), Verdict::Keep);
        let recent = Facts {
            age_days: 14,
            ..old
        };
        assert_eq!(verdict(&recent), Verdict::Keep);

        // A checkout of the default branch, or one at its tip, isn't merged work.
        let on_main = |age_days| Facts {
            branch: Some("main".into()),
            age_days,
            ..clean_merged()
        };
        assert_eq!(verdict(&on_main(3)), Verdict::Keep);
        assert_eq!(
            verdict(&on_main(30)),
            stale("Last Git activity 30 days ago", None)
        );
        let at_tip = Facts {
            at_default_tip: true,
            ..clean_merged()
        };
        assert_eq!(verdict(&at_tip), Verdict::Keep);
        let local_main = Facts {
            branch: Some("main".into()),
            default: Some("main".into()),
            ..clean_merged()
        };
        assert_eq!(verdict(&local_main), Verdict::Keep);

        // Listed without Remove, one reason each.
        let blocked = |safety| {
            verdict(&Facts {
                safety,
                ..clean_merged()
            })
        };
        let cases = [
            (
                Safety {
                    nested: true,
                    ..safe()
                },
                "Holds another worktree",
            ),
            (
                Safety {
                    dirty: true,
                    ..safe()
                },
                "Uncommitted changes",
            ),
            (
                Safety {
                    unpushed: Some(3),
                    ..safe()
                },
                "3 commits not pushed",
            ),
            (
                Safety {
                    unpushed: Some(1),
                    ..safe()
                },
                "1 commit not pushed",
            ),
            (
                Safety {
                    unpushed: None,
                    ..safe()
                },
                "Couldn't check what's pushed",
            ),
            (
                Safety {
                    ignored: Some(vec![".env".into(), ".omc/".into()]),
                    ..safe()
                },
                "Ignored files: .env, .omc/",
            ),
            (
                Safety {
                    ignored: Some(["a", "b", "c", "d"].map(String::from).into()),
                    ..safe()
                },
                "Ignored files: a, b, c, …",
            ),
            (
                Safety {
                    ignored: None,
                    ..safe()
                },
                "Couldn't check ignored files",
            ),
        ];
        for (safety, why) in cases {
            assert_eq!(blocked(safety), stale(MERGED, Some(why)));
        }
    }

    #[test]
    fn only_build_output_may_be_ignored() {
        let status = concat!(
            "!! target/\0!! app/node_modules/\0!! ios/build/\0!! web/.next/\0",
            "!! src/__pycache__/\0!! .venv/\0!! DerivedData/\0",
            "!! .env\0!! .omc/\0!! notes/targets.txt\0",
            "?? new.txt\0 M src/lib.rs\0",
        );
        assert_eq!(
            unrebuildable(status),
            [".env", ".omc/", "notes/targets.txt"]
        );
        assert!(unrebuildable("").is_empty());
    }

    #[test]
    fn simctl_counts() {
        let json = r#"{"devices": {
            "com.apple.CoreSimulator.SimRuntime.iOS-26-5": [
                {"state": "Booted", "isAvailable": true, "name": "iPhone 17e"},
                {"state": "Shutdown", "isAvailable": true, "name": "iPhone Air"}
            ],
            "com.apple.CoreSimulator.SimRuntime.iOS-17-0": [
                {"state": "Shutdown", "isAvailable": false, "dataPathSize": 1048576, "name": "Old"},
                {"state": "Booted", "isAvailable": false, "name": "Older"}
            ]
        }}"#;
        assert_eq!(
            parse_simctl(json),
            Some(Simulators {
                booted: 2,
                unavailable: 2,
                unavailable_bytes: 1 << 20,
            })
        );
        assert_eq!(parse_simctl("not json"), None);
    }

    #[test]
    fn du_and_autoremove_parse() {
        assert_eq!(
            parse_du("4823004\t/Users/me/.npm/_cacache\n"),
            Some(4823004 * 1024)
        );
        assert_eq!(parse_du(""), None);
        assert_eq!(
            parse_autoremove("==> Would autoremove 2 unneeded formulae:\nlibfoo\nlibbar\n"),
            ["libfoo", "libbar"]
        );
        assert!(parse_autoremove("").is_empty());
    }

    #[test]
    fn vms_group_by_product() {
        let ps = "\
3419536 /System/Library/Frameworks/Virtualization.framework/Versions/A/XPCServices/com.apple.Virtualization.VirtualMachine.xpc/Contents/MacOS/com.apple.Virtualization.VirtualMachine
  59088 /Applications/OrbStack.app/Contents/MacOS/OrbStack
   1000 /Applications/OrbStack.app/Contents/MacOS/OrbStack Helper
2000000 /Users/me/Library/Android/sdk/emulator/qemu/darwin-aarch64/qemu-system-aarch64
   4000 /Users/me/Library/Android/sdk/emulator/emulator
 500000 /Applications/Docker.app/Contents/MacOS/com.docker.backend
   3000 /opt/homebrew/bin/limactl
 800000 /opt/homebrew/bin/qemu-system-x86_64
 700000 /Applications/UTM.app/Contents/XPCServices/QEMUHelper.xpc/Contents/MacOS/QEMULauncher
 600000 /Applications/Parallels Desktop.app/Contents/MacOS/prl_vm_app
  12000 /opt/homebrew/bin/colima
  90000 /Applications/Safari.app/Contents/MacOS/Safari
 garbage
";
        assert_eq!(
            parse_vms(ps),
            [
                ("Apple Virtualization", 3419536 * 1024),
                ("Android emulator", 2004000 * 1024),
                ("QEMU", 800000 * 1024),
                ("UTM", 700000 * 1024),
                ("Parallels", 600000 * 1024),
                ("Docker", 500000 * 1024),
                ("OrbStack", 60088 * 1024),
                ("Colima", 12000 * 1024),
                ("Lima", 3000 * 1024),
            ]
        );
    }

    #[test]
    fn failure_shows_status_and_last_stderr_line() {
        assert_eq!(
            failure(Some(1), "warning\nError: locked\n\n"),
            "Exit 1 · Error: locked"
        );
        assert_eq!(failure(Some(2), ""), "Exit 2");
        assert_eq!(failure(None, ""), "Stopped by a signal");
    }

    /// Read-only: runs the three Checks on this Mac and prints what they found.
    /// `cargo test -p agentpulse-app tidy::tests::checks_on_this_mac -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn checks_on_this_mac() {
        println!("{:#?}", check_caches());
        let repo = env!("CARGO_MANIFEST_DIR").to_string();
        println!("{:#?}", check_worktrees(&[repo], &[]));
        println!("{:#?}", check_mac());
    }
}
