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
    Destination,
    Link,
    Missing,
    Orphan,
    Invalid,
    Version { found: i64, latest: usize },
    Migration(usize),
    Commit,
    Setup,
    Io,
}

impl std::fmt::Display for OpenIssue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "history open failed ({self:?})")
    }
}

impl std::error::Error for OpenIssue {}

/// Local launch feedback only. Never discover backups by scanning filenames.
#[derive(Debug)]
pub enum BackupReceipt {
    Unconfirmed(PathBuf),
    Saved(PathBuf),
    Upgraded(PathBuf),
}

impl std::fmt::Display for BackupReceipt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("history open failed after backup publication")
    }
}

impl OpenIssue {
    pub fn classify(err: &anyhow::Error) -> Self {
        // Concrete system errors take precedence over the surrounding step.
        if let Some(e) = err.downcast_ref::<io::Error>() {
            return match e.kind() {
                io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::Space,
                #[cfg(target_os = "macos")]
                _ if e.raw_os_error() == Some(45) => Self::Destination, // ENOTSUP
                io::ErrorKind::Unsupported => Self::Destination,
                io::ErrorKind::NotFound => Self::Missing,
                io::ErrorKind::PermissionDenied
                | io::ErrorKind::ReadOnlyFilesystem
                | io::ErrorKind::AlreadyExists
                | io::ErrorKind::NotADirectory => Self::Access,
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
            Some(ErrorCode::SystemIoFailure) => Self::Io,
            _ => err.downcast_ref::<Self>().copied().unwrap_or(Self::Setup),
        }
    }
}

fn regular_file(path: &Path) -> Result<bool> {
    Ok(regular_file_len(path)?.is_some())
}

fn regular_file_len(path: &Path) -> Result<Option<u64>> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            ensure!(m.is_file() && m.nlink() == 1, OpenIssue::Link);
            ensure!(m.uid() == uid(), OpenIssue::Access);
            Ok(Some(m.len()))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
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

fn stage_name(name: &std::ffi::OsStr) -> bool {
    name.to_ascii_lowercase()
        .to_str()
        .and_then(|s| s.strip_prefix(".agentpulse-")?.strip_suffix(".tmp"))
        .is_some_and(|id| id.len() == 24 && id.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn prepare(path: &Path) -> Result<(PathBuf, bool)> {
    let path = std::path::absolute(path)?;
    let dir = path.parent().context("missing data directory")?;
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let dir = dir.canonicalize()?;
    let mut path = dir.join(path.file_name().context("missing database name")?);
    let mut sidecars = companions(&path)?;
    // Resolving the whole chain at once could skip committed WAL at an alias.
    // Resolve only parents so each relative link starts in its real directory.
    let mut hops = 0;
    while path.is_symlink() {
        ensure!(hops < 40 && !sidecars, OpenIssue::Link);
        hops += 1;
        let target = fs::read_link(&path)?;
        // A trailing slash or "/." requires a directory. file_name would strip it.
        let raw = target.as_os_str().as_encoded_bytes();
        ensure!(
            !raw.ends_with(b"/") && !raw.ends_with(b"/."),
            OpenIssue::Link
        );
        let target = path.with_file_name(target);
        let dir = target.parent().ok_or(OpenIssue::Link)?.canonicalize()?;
        let name = target.file_name().ok_or(OpenIssue::Link)?;
        ensure!(
            !name
                .to_ascii_lowercase()
                .as_encoded_bytes()
                .starts_with(b"agentpulse-schema-")
                && !stage_name(name)
                && !dir.file_name().is_some_and(stage_name),
            OpenIssue::Link
        );
        path = dir.join(name);
        sidecars = companions(&path)?;
    }
    let linked = hops != 0;
    let size = regular_file_len(&path)?;
    // SQLite can discard recovery data on opening an empty placeholder.
    // A lone shared-memory index contains no history.
    if sidecars && size.unwrap_or(0) == 0 {
        for suffix in ["-wal", "-journal"] {
            let mut name = path.as_os_str().to_owned();
            name.push(suffix);
            if let Some(bytes) = regular_file_len(Path::new(&name))? {
                ensure!(size.is_some() && bytes == 0, OpenIssue::Orphan);
            }
        }
    }
    if size.is_none() {
        ensure!(!linked, OpenIssue::Missing);
        match private_file(&path) {
            Ok(_) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                ensure!(regular_file(&path)?, OpenIssue::Access)
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok((path, linked))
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
    let mut receipt = None;
    match open_inner(path, &mut receipt) {
        Ok(conn) => Ok((conn, receipt.map(BackupReceipt::into_path))),
        Err(err) => Err(match receipt {
            Some(info) => err.context(info),
            None => err,
        }),
    }
}

impl BackupReceipt {
    fn into_path(self) -> PathBuf {
        match self {
            Self::Unconfirmed(path) | Self::Saved(path) | Self::Upgraded(path) => path,
        }
    }
}

fn open_inner(path: &Path, receipt: &mut Option<BackupReceipt>) -> Result<Connection> {
    let (path, linked) = prepare(path)?;
    let mut conn = connect(&path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    let check = |c: &Connection| version(c, MIGRATIONS);
    // SQLITE_OPEN_READ_WRITE may silently yield a read-only connection.
    ensure!(!conn.is_readonly(rusqlite::MAIN_DB)?, OpenIssue::Access);
    let current = check(&conn)?;
    if linked {
        // Never chmod or initialize an unrelated file reached through a link.
        ensure!(
            current > 0
                && conn
                    .prepare(
                        "SELECT sessions.session_id, usage_events.event_id, ingest_files.offset
                 FROM sessions, usage_events, ingest_files LIMIT 0"
                    )
                    .is_ok(),
            OpenIssue::Link
        );
    }
    let upgrading = current < MIGRATIONS.len();
    if upgrading {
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
            }
            protect(&path)?;
            if old > 0 {
                snapshot(&path, old, receipt)?;
            }
            apply_migrations(&tx, MIGRATIONS, old)?;
            #[cfg(test)]
            interrupt("migrated");
        }
        tx.commit().context(OpenIssue::Commit)?;
        if let Some(info) = receipt.take() {
            *receipt = Some(BackupReceipt::Upgraded(info.into_path()));
        }
        #[cfg(test)]
        interrupt("committed");
    }
    conn.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)?;
    if receipt.is_none() {
        protect(&path)?;
    }
    #[cfg(test)]
    if tests::fault("late") {
        return Err(OpenIssue::Setup.into());
    }
    configure_journal(&conn, upgrading)?;
    Ok(conn)
}

fn configure_journal(conn: &Connection, upgrading: bool) -> Result<()> {
    // A WAL switch can write the header and requires autocommit. A competing
    // reader may still block promotion after the migration has committed.
    let mode = match conn
        .pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get::<_, String>(0))
    {
        Ok(mode) => mode,
        Err(e)
            if upgrading
                && conn.is_autocommit()
                && matches!(
                    e.sqlite_error_code(),
                    Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
                ) =>
        {
            conn.pragma_query_value(None, "journal_mode", |r| r.get(0))?
        }
        Err(e) => return Err(e.into()),
    };
    ensure!(conn.is_autocommit(), OpenIssue::Setup);
    match mode.as_str() {
        "wal" => {
            if upgrading {
                conn.pragma_update(None, "fullfsync", false)?;
            }
            conn.pragma_update(None, "synchronous", "NORMAL")?;
        }
        "delete" | "truncate" | "persist" => conn.pragma_update(None, "synchronous", "EXTRA")?,
        _ => return Err(OpenIssue::Setup.into()),
    }
    Ok(())
}

// A mode of 0600 alone does not revoke inherited macOS ACL grants. Clear them
// only on our own new objects, before SQLite can write history or sidecars.
#[cfg(target_os = "macos")]
fn clear_acl(file: &File) -> io::Result<()> {
    use std::ffi::c_void;
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn acl_init(count: i32) -> *mut c_void;
        fn acl_set_fd(fd: i32, acl: *mut c_void) -> i32;
        fn acl_free(acl: *mut c_void) -> i32;
    }
    // SAFETY: acl_init returns a fresh empty ACL or null. Both handles live
    // through acl_set_fd and the non-null allocation is released exactly once.
    unsafe {
        let acl = acl_init(0);
        if acl.is_null() {
            return Err(io::Error::last_os_error());
        }
        let failed = (acl_set_fd(file.as_raw_fd(), acl) != 0).then(io::Error::last_os_error);
        acl_free(acl);
        failed.map_or(Ok(()), Err)
    }
}

fn snapshot(path: &Path, old: usize, receipt: &mut Option<BackupReceipt>) -> Result<()> {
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
    let bytes = u64::try_from(bytes)?;
    let id: String = read.query_row("SELECT lower(hex(randomblob(12)))", [], |r| r.get(0))?;
    let stage = parent.join(format!(".agentpulse-{id}.tmp"));
    let final_path = parent.join(format!("agentpulse-schema-{old}-{id}.db"));
    with_staging(&stage, |staging, tmp, file| {
        #[cfg(target_os = "macos")]
        clear_acl(file)?;
        check_file(tmp, file)?;
        let mut dest = connect(tmp, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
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
        validate(tmp, file, old, bytes).map_err(|err| {
            if OpenIssue::classify(&err) == OpenIssue::Setup {
                err.context(OpenIssue::Invalid)
            } else {
                err
            }
        })?;
        #[cfg(test)]
        interrupt("validated");
        sync(file)?;
        ensure!(!companions(&final_path)?, OpenIssue::Access);
        publish(tmp, &final_path)?;
        *receipt = Some(BackupReceipt::Unconfirmed(final_path.clone()));
        #[cfg(test)]
        interrupt("renamed");
        #[cfg(test)]
        if tests::fault("unconfirmed") {
            return Err(io::Error::other("simulated sync error").into());
        }
        sync(&dir)?;
        sync(staging)?;
        check_file(&final_path, file)?;
        ensure!(file.metadata()?.len() == bytes, OpenIssue::Invalid);
        *receipt = Some(BackupReceipt::Saved(final_path));
        #[cfg(test)]
        interrupt("published");
        Ok(())
    })?;
    reader.close().map_err(|(_, e)| e)?;
    Ok(())
}

fn with_staging(stage: &Path, write: impl FnOnce(&File, &Path, &File) -> Result<()>) -> Result<()> {
    fs::DirBuilder::new().mode(0o700).create(stage)?;
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "macos")]
    options.custom_flags(0x0010_0000 | 0x0000_0100); // O_DIRECTORY | O_NOFOLLOW
    let staging = options.open(stage)?;
    let outcome = (|| -> Result<()> {
        #[cfg(target_os = "macos")]
        clear_acl(&staging)?;
        let tmp = stage.join("copy.db");
        let file = private_file(&tmp)?;
        let result = write(&staging, &tmp, &file);
        if result.is_err() && same_file(&tmp, &file).unwrap_or(false) {
            let _ = fs::remove_file(&tmp);
        }
        result
    })();
    if same_file(stage, &staging).unwrap_or(false) {
        // Never recurse into a directory with unexpected entries.
        let _ = fs::remove_dir(stage);
    }
    outcome
}

fn same_file(path: &Path, file: &File) -> io::Result<bool> {
    let entry = fs::symlink_metadata(path)?;
    let fd = file.metadata()?;
    Ok((entry.dev(), entry.ino()) == (fd.dev(), fd.ino()))
}

fn check_file(path: &Path, file: &File) -> Result<()> {
    ensure!(
        regular_file(path)? && same_file(path, file)? && !companions(path)?,
        OpenIssue::Access
    );
    // Some volumes synthesize owner execute permission. Only the owner
    // may read or write, and both must be available to that owner.
    ensure!(
        file.metadata()?.mode() & 0o677 == 0o600,
        OpenIssue::Destination
    );
    Ok(())
}

fn validate(path: &Path, file: &File, old: usize, bytes: u64) -> Result<()> {
    check_file(path, file)?;
    ensure!(file.metadata()?.len() == bytes, OpenIssue::Invalid);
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
