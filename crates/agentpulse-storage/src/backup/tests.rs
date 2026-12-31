use super::*;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;
use tempfile::tempdir;

fn legacy(path: &Path, old: usize) -> Connection {
    let mut c = Connection::open(path).unwrap();
    migrate(&mut c, &MIGRATIONS[..old]).unwrap();
    c.execute_batch("INSERT INTO ingest_files (path,offset) VALUES ('synthetic', 123)")
        .unwrap();
    c
}

fn offset(c: &Connection) -> i64 {
    c.query_row("SELECT offset FROM ingest_files", [], |r| r.get(0))
        .unwrap()
}

fn copies(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            p.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("agentpulse-schema-")
        })
        .collect()
}

#[test]
fn all_legacy_schemas_have_one_private_standalone_backup() {
    for n in 1..=6 {
        let dir = tempdir().unwrap();
        let db = dir.path().join("agentpulse.db");
        drop(legacy(&db, n));
        let (c, backup) = open(&db).unwrap();
        let backup = backup.unwrap();
        assert_eq!(version(&c, MIGRATIONS).unwrap(), 7);
        assert!(
            backup
                .file_name()
                .unwrap()
                .to_str()
                .unwrap()
                .starts_with(&format!("agentpulse-schema-{n}-"))
        );
        assert_eq!(backup.metadata().unwrap().mode() & 0o777, 0o600);
        assert!(!companions(&backup).unwrap());
        let v = connect(&backup, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
        assert_eq!(version(&v, MIGRATIONS).unwrap(), n);
        assert_eq!(offset(&v), 123);
        drop(c);
        assert!(open(&db).unwrap().1.is_none());
        assert_eq!(copies(dir.path()).len(), 1);
    }
}

#[test]
fn only_an_empty_schema_zero_is_a_new_install() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("agentpulse.db");
    assert!(open(&db).unwrap().1.is_none());
    let c = Connection::open(&db).unwrap();
    for n in [0, 8, -1] {
        c.pragma_update(None, "user_version", n).unwrap();
        assert!(open(&db).is_err());
        assert_eq!(
            c.query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))
                .unwrap(),
            n
        );
    }
    assert!(copies(dir.path()).is_empty());
}

#[test]
fn includes_committed_frames_without_checkpointing_or_copying_wal() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("agentpulse.db");
    let c = legacy(&db, 6);
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; UPDATE ingest_files SET offset=321",
    )
    .unwrap();
    let bare = dir.path().join("baseline.db");
    fs::copy(&db, &bare).unwrap();
    assert_eq!(offset(&Connection::open(bare).unwrap()), 123);
    let (_, file) = open(&db).unwrap();
    let file = file.unwrap();
    assert!(!companions(&file).unwrap());
    assert_eq!(offset(&Connection::open(file).unwrap()), 321);
}

#[test]
fn refuses_unsafe_names_and_never_replaces_an_entry() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("db");
    let victim = dir.path().join("private");
    fs::write(&victim, b"untouched").unwrap();
    for name in ["db", "db-wal", "db-shm", "db-journal"] {
        let link = dir.path().join(name);
        symlink(&victim, &link).unwrap();
        assert!(open(&path).is_err());
        fs::remove_file(link).unwrap();
    }
    fs::hard_link(&victim, &path).unwrap();
    assert!(open(&path).is_err());
    fs::remove_file(&path).unwrap();
    symlink(dir.path(), &path).unwrap();
    assert!(open(&path.join("other.db")).is_err());
    let tmp = dir.path().join("stage");
    private_file(&tmp).unwrap();
    assert!(publish(&tmp, &path).is_err());
    assert!(publish(&tmp, &victim).is_err());
    assert!(tmp.exists());
    assert_eq!(fs::read(victim).unwrap(), b"untouched");
}

#[test]
fn unwritable_directory_preserves_the_original() {
    if uid() == 0 {
        return;
    }
    let dir = tempdir().unwrap();
    let db = dir.path().join("db");
    drop(legacy(&db, 6));
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();
    let result = open(&db);
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
    assert!(result.is_err());
    assert_eq!(
        version(&Connection::open(db).unwrap(), MIGRATIONS).unwrap(),
        6
    );
}

pub(super) fn fault(name: &str) -> bool {
    std::env::var("AP_STORAGE_TEST_FAULT").as_deref() == Ok(name)
}

fn launch(path: &Path, stage: &str) -> Command {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "backup::tests::child"])
        .env("AP_STORAGE_TEST_DB", path)
        .env("AP_STORAGE_TEST_FAULT", stage);
    cmd
}

#[test]
fn child() {
    let Some(path) = std::env::var_os("AP_STORAGE_TEST_DB") else {
        return;
    };
    let result = open(Path::new(&path));
    if fault("invalid") || fault("full") {
        let err = result.unwrap_err();
        assert_eq!(
            OpenIssue::classify(&err),
            if fault("invalid") {
                OpenIssue::Invalid
            } else {
                OpenIssue::Space
            },
            "{err:?}"
        );
    } else {
        result.unwrap();
    }
}

#[test]
fn failed_copy_does_not_migrate_and_reopen_retries() {
    for fault in ["invalid", "full"] {
        let dir = tempdir().unwrap();
        let db = dir.path().join("db");
        drop(legacy(&db, 6));
        assert!(launch(&db, fault).status().unwrap().success());
        assert_eq!(
            version(&Connection::open(&db).unwrap(), MIGRATIONS).unwrap(),
            6
        );
        assert!(copies(dir.path()).is_empty());
        assert!(open(&db).unwrap().1.is_some());
    }
}

#[test]
fn interrupted_upgrades_keep_old_copies_and_recheck_the_source() {
    for wal in [false, true] {
        for stage in ["validated", "renamed", "published", "migrated", "committed"] {
            let dir = tempdir().unwrap();
            let db = dir.path().join("db");
            let source = legacy(&db, 6);
            if wal {
                source
                    .execute_batch("PRAGMA journal_mode=WAL; UPDATE ingest_files SET offset=234")
                    .unwrap();
                source
                    .set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
                    .unwrap();
            }
            drop(source);
            assert_eq!(launch(&db, stage).status().unwrap().code(), Some(42));
            let c = Connection::open(&db).unwrap();
            let committed = stage == "committed";
            assert_eq!(
                version(&c, MIGRATIONS).unwrap(),
                if committed { 7 } else { 6 }
            );
            let kept = copies(dir.path());
            assert_eq!(kept.len(), usize::from(stage != "validated"));
            if !committed {
                c.execute_batch("UPDATE ingest_files SET offset=456")
                    .unwrap();
            }
            drop(c);
            let (_, fresh) = open(&db).unwrap();
            if committed {
                assert!(fresh.is_none());
            } else {
                assert_eq!(offset(&Connection::open(fresh.unwrap()).unwrap()), 456);
            }
            for file in kept {
                assert_eq!(
                    offset(&Connection::open(file).unwrap()),
                    if wal { 234 } else { 123 }
                );
            }
        }
    }
}

#[test]
fn concurrent_processes_reserve_one_snapshot() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("db");
    let c = legacy(&db, 6);
    c.execute_batch("BEGIN IMMEDIATE; UPDATE ingest_files SET offset=222")
        .unwrap();
    let mut a = launch(&db, "normal").spawn().unwrap();
    let mut b = launch(&db, "normal").spawn().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(copies(dir.path()).is_empty());
    c.execute_batch("COMMIT").unwrap();
    assert!(a.wait().unwrap().success());
    assert!(b.wait().unwrap().success());
    let backups = copies(dir.path());
    assert_eq!(backups.len(), 1);
    assert_eq!(offset(&Connection::open(&backups[0]).unwrap()), 222);
}

#[test]
fn mismatched_schema_and_orphan_journal_are_never_treated_as_empty() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("db");
    fs::write(dir.path().join("db-wal"), b"orphan").unwrap();
    assert!(open(&db).is_err());
    assert!(!db.exists());
    fs::remove_file(dir.path().join("db-wal")).unwrap();
    let c = legacy(&db, 5);
    c.pragma_update(None, "user_version", 6).unwrap();
    drop(c);
    let error = open(&db).unwrap_err();
    assert_eq!(OpenIssue::classify(&error), OpenIssue::Invalid);
    assert!(copies(dir.path()).is_empty());
    assert_eq!(offset(&Connection::open(db).unwrap()), 123);
}

#[test]
fn later_migration_failure_rolls_back_every_step() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("db");
    let c = legacy(&db, 1);
    // Name collision in migration 4, after migration 2 cleared the cursors.
    c.execute_batch("CREATE VIEW tracked_processes AS SELECT 1")
        .unwrap();
    drop(c);
    assert!(open(&db).is_err());
    let c = Connection::open(&db).unwrap();
    assert_eq!(version(&c, MIGRATIONS).unwrap(), 1);
    assert_eq!(offset(&c), 123);
    assert_eq!(copies(dir.path()).len(), 1);
}
