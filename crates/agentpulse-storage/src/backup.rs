//! Keep SQLite's writer reservation through publication and schema commit.
//! A second, independent reader sees committed WAL frames. sqlite3_backup_step
//! would return BUSY if we used the connection holding the write transaction.
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use rusqlite::{
    Connection, ErrorCode, OpenFlags, TransactionBehavior,
    backup::{Backup, StepResult},
    config::DbConfig,
};

use super::{MIGRATIONS, apply_migrations, migrate, version};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenIssue {
    Busy,
    Space,
    Access,
    Invalid,
    Version,
    Io,
}

impl std::fmt::Display for OpenIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "history open failed ({self:?})")
    }
}

impl std::error::Error for OpenIssue {}

impl OpenIssue {
    pub fn classify(err: &anyhow::Error) -> Self {
        if let Some(issue) = err.downcast_ref::<Self>() {
            return *issue;
        }
        if let Some(e) = err.downcast_ref::<io::Error>() {
            return match e.kind() {
                io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::Space,
                io::ErrorKind::PermissionDenied | io::ErrorKind::AlreadyExists => Self::Access,
                _ => Self::Io,
            };
        }
        match err
            .downcast_ref::<rusqlite::Error>()
            .and_then(|e| e.sqlite_error_code())
        {
            Some(ErrorCode::DiskFull) => Self::Space,
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Self::Busy,
            Some(ErrorCode::CannotOpen | ErrorCode::PermissionDenied | ErrorCode::ReadOnly) => {
                Self::Access
            }
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => Self::Invalid,
            _ => Self::Io,
        }
    }
}

fn regular_file(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            ensure!(
                m.is_file() && m.nlink() == 1 && m.uid() == uid(),
                OpenIssue::Access
            );
            Ok(true)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}

fn uid() -> u32 {
    unsafe extern "C" {
        fn geteuid() -> u32;
    }
    // SAFETY: geteuid has no arguments or preconditions.
    unsafe { geteuid() }
}

fn companions(path: &Path) -> Result<bool> {
    let mut found = false;
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        found |= regular_file(Path::new(&name))?;
    }
    Ok(found)
}

fn prepare(path: &Path) -> Result<PathBuf> {
    let path = std::path::absolute(path)?;
    let dir = path.parent().context("missing data directory")?;
    // macOS uses system aliases for /tmp and /var (including TMPDIR).
    for part in dir.ancestors() {
        if cfg!(target_os = "macos") && (part == Path::new("/tmp") || part == Path::new("/var")) {
            continue;
        }
        match fs::symlink_metadata(part) {
            Ok(m) => ensure!(m.is_dir(), OpenIssue::Access),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let dir = dir.canonicalize()?;
    let meta = dir.metadata()?;
    ensure!(
        meta.uid() == uid() && meta.mode() & 0o022 == 0,
        OpenIssue::Access
    );
    let path = dir.join(path.file_name().context("missing database name")?);
    let sidecars = companions(&path)?;
    if !regular_file(&path)? {
        ensure!(!sidecars, OpenIssue::Invalid);
        match private_file(&path) {
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                ensure!(regular_file(&path)?, OpenIssue::Access)
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(path)
}

// Avoid following a link or opening an extra source descriptor. Closing one
// during a transaction could release this process's SQLite file locks.
fn protect(path: &Path) -> Result<()> {
    if fs::symlink_metadata(path)?.mode() & 0o077 == 0 {
        return Ok(());
    }
    ensure!(regular_file(path)?, OpenIssue::Access);
    #[cfg(target_os = "macos")]
    {
        use std::ffi::{CString, c_char};
        use std::os::unix::ffi::OsStrExt;
        unsafe extern "C" {
            fn lchmod(path: *const c_char, mode: u16) -> i32;
        }
        let path = CString::new(path.as_os_str().as_bytes())?;
        // SAFETY: path is a live NUL-terminated string. lchmod does not follow links.
        if unsafe { lchmod(path.as_ptr(), 0o600) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
    }
    #[cfg(not(target_os = "macos"))]
    fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
    Ok(())
}

fn private_file(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

fn connect(path: &Path, access: OpenFlags) -> Result<Connection> {
    let c = Connection::open_with_flags(
        path,
        access
            | OpenFlags::SQLITE_OPEN_NOFOLLOW
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_PRIVATE_CACHE,
    )?;
    Ok(c)
}

pub(super) fn open(path: &Path) -> Result<(Connection, Option<PathBuf>)> {
    let path = prepare(path)?;
    let mut conn = connect(&path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    let mut published = None;
    let check = |c: &Connection| version(c, MIGRATIONS);
    if check(&conn)? < MIGRATIONS.len() {
        conn.execute_batch("PRAGMA synchronous=EXTRA; PRAGMA fullfsync=ON;")?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let old = check(&tx)?;
        if old < MIGRATIONS.len() {
            if old == 0 {
                ensure!(
                    !tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |r| r
                        .get::<_, bool>(0))?,
                    OpenIssue::Invalid
                );
            } else {
                published = Some(snapshot(&path, old)?);
            }
            protect(&path)?;
            apply_migrations(&tx, MIGRATIONS, old)?;
            #[cfg(test)]
            interrupt("migrated");
        }
        tx.commit()?;
        #[cfg(test)]
        interrupt("committed");
        conn.pragma_update(None, "fullfsync", false)?;
    }
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)?;
    // Changing the journal mode would release the reservation. A rollback-mode
    // upgrade keeps its journal for this launch and can enter WAL on next open.
    if published.is_none() {
        protect(&path)?;
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get::<_, String>(0))?;
    }
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok((conn, published))
}

fn snapshot(path: &Path, old: usize) -> Result<PathBuf> {
    let parent = path.parent().context("missing data directory")?;
    let dir = File::open(parent)?;
    let mut reader = connect(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let read = reader.transaction()?;
    ensure!(version(&read, MIGRATIONS)? == old, OpenIssue::Invalid);
    let bytes: i64 = read.query_row(
        "SELECT page_size * page_count FROM pragma_page_count, pragma_page_size",
        [],
        |r| r.get(0),
    )?;
    let id: String = read.query_row("SELECT lower(hex(randomblob(12)))", [], |r| r.get(0))?;
    let tmp = parent.join(format!(".agentpulse-{id}.tmp"));
    let final_path = parent.join(format!("agentpulse-schema-{old}-{id}.db"));
    let file = private_file(&tmp)?;
    let outcome = (|| -> Result<()> {
        ensure!(!companions(&tmp)?, OpenIssue::Access);
        let mut dest = connect(&tmp, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        #[cfg(test)]
        if tests::fault("full") {
            dest.execute_batch("PRAGMA max_page_count=1")?;
        }
        dest.execute_batch("PRAGMA synchronous=FULL; PRAGMA fullfsync=ON;")?;
        {
            let backup = Backup::new(&read, &mut dest)?;
            loop {
                match backup.step(1024)? {
                    StepResult::Done => break,
                    StepResult::More => continue,
                    _ => return Err(OpenIssue::Busy.into()),
                }
            }
        }
        read.commit()?;
        let mode: String = dest.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get(0))?;
        ensure!(mode == "delete", OpenIssue::Invalid);
        dest.close().map_err(|(_, e)| e)?;
        #[cfg(test)]
        if tests::fault("invalid") {
            file.set_len(0)?;
        }
        validate(&tmp, &file, old, bytes.try_into()?)?;
        #[cfg(test)]
        interrupt("validated");
        sync(&file)?;
        ensure!(!companions(&final_path)?, OpenIssue::Access);
        publish(&tmp, &final_path)?;
        #[cfg(test)]
        interrupt("renamed");
        sync(&dir)?;
        #[cfg(test)]
        interrupt("published");
        Ok(())
    })();
    if outcome.is_err() && same_file(&tmp, &file).unwrap_or(false) {
        let _ = fs::remove_file(&tmp);
    }
    outcome?;
    reader.close().map_err(|(_, e)| e)?;
    Ok(final_path)
}

fn same_file(path: &Path, file: &File) -> io::Result<bool> {
    let entry = fs::symlink_metadata(path)?;
    let fd = file.metadata()?;
    Ok((entry.dev(), entry.ino()) == (fd.dev(), fd.ino()))
}

fn validate(path: &Path, file: &File, old: usize, bytes: u64) -> Result<()> {
    let m = file.metadata()?;
    ensure!(
        same_file(path, file)? && m.mode() & 0o777 == 0o600 && m.nlink() == 1 && !companions(path)?,
        OpenIssue::Access
    );
    ensure!(m.len() == bytes, OpenIssue::Invalid);
    let copy = connect(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    ensure!(version(&copy, MIGRATIONS)? == old, OpenIssue::Invalid);
    let mut expected = Connection::open_in_memory()?;
    migrate(&mut expected, &MIGRATIONS[..old])?;
    ensure!(schema(&copy)? == schema(&expected)?, OpenIssue::Invalid);
    {
        let mut stmt = copy.prepare("PRAGMA quick_check(1)")?;
        let mut rows = stmt.query([])?;
        ensure!(
            rows.next()?
                .context("missing check result")?
                .get::<_, String>(0)?
                == "ok"
                && rows.next()?.is_none(),
            OpenIssue::Invalid
        );
    }
    copy.close().map_err(|(_, e)| e)?;
    ensure!(!companions(path)?, OpenIssue::Invalid);
    Ok(())
}

fn schema(c: &Connection) -> Result<Vec<(String, String)>> {
    Ok(c.prepare(
        "SELECT s.name, p.name FROM sqlite_schema s, pragma_table_info(s.name) p
        WHERE s.type='table' AND s.name NOT LIKE 'sqlite_%' ORDER BY s.name, p.cid",
    )?
    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
    .collect::<rusqlite::Result<_>>()?)
}

#[cfg(target_os = "macos")]
fn publish(tmp: &Path, dest: &Path) -> io::Result<()> {
    use std::ffi::{CString, c_char};
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn renamex_np(from: *const c_char, to: *const c_char, flags: u32) -> i32;
    }
    const RENAME_EXCL: u32 = 4;
    let from = CString::new(tmp.as_os_str().as_bytes())?;
    let to = CString::new(dest.as_os_str().as_bytes())?;
    // SAFETY: both C strings stay alive through the call. Never replace an entry.
    if unsafe { renamex_np(from.as_ptr(), to.as_ptr(), RENAME_EXCL) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn publish(tmp: &Path, dest: &Path) -> io::Result<()> {
    fs::hard_link(tmp, dest)?;
    fs::remove_file(tmp)
}

fn sync(file: &File) -> io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        use std::os::fd::AsRawFd;
        unsafe extern "C" {
            fn fcntl(fd: i32, cmd: i32, ...) -> i32;
        }
        const F_FULLFSYNC: i32 = 51;
        // SAFETY: file owns the live descriptor. F_FULLFSYNC takes no argument.
        if unsafe { fcntl(file.as_raw_fd(), F_FULLFSYNC) } != 0 {
            return Err(io::Error::last_os_error());
        }
    }
    #[cfg(not(target_os = "macos"))]
    file.sync_all()?;
    Ok(())
}

#[cfg(test)]
fn interrupt(stage: &str) {
    if tests::fault(stage) {
        std::process::exit(42);
    }
}

#[cfg(test)]
mod tests;
