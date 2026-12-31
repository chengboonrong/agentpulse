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
        .filter(|p| p.extension().is_some_and(|ext| ext == "db"))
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
    assert!(open(&path).is_err());
    let tmp = dir.path().join("stage");
    private_file(&tmp).unwrap();
    assert!(publish(&tmp, &path).is_err());
    assert!(publish(&tmp, &victim).is_err());
    assert!(tmp.exists());
    assert_eq!(fs::read(victim).unwrap(), b"untouched");
}

#[test]
fn directory_aliases_allow_new_current_and_legacy_histories_in_shared_folders() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("real");
    let alias = dir.path().join("alias");
    symlink(&target, &alias).unwrap();
    assert!(open(&alias.join("db")).is_err());
    assert!(!target.exists());
    fs::create_dir(&target).unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o775)).unwrap();
    assert!(open(&alias.join("new.db")).unwrap().1.is_none());
    assert!(open(&target.join("new.db")).unwrap().1.is_none());
    assert!(open(&alias.join("new.db")).unwrap().1.is_none());
    drop(legacy(&target.join("db"), 6));
    let (conn, saved) = open(&alias.join("db")).unwrap();
    let saved = saved.unwrap();
    assert_eq!(saved.parent().unwrap(), target.canonicalize().unwrap());
    assert_eq!(target.metadata().unwrap().mode() & 0o777, 0o775);
    assert_eq!(offset(&Connection::open(saved).unwrap()), 123);
    assert_eq!(copies(&target).len(), 1);
    let mode: String = conn
        .pragma_query_value(None, "journal_mode", |r| r.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
    assert_eq!(
        conn.pragma_query_value(None, "synchronous", |r| r.get::<_, i32>(0))
            .unwrap(),
        1
    );
}

#[test]
fn shared_parent_alone_permits_upgrades() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("db");
    drop(legacy(&db, 6));
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o775)).unwrap();
    assert!(open(&db).unwrap().1.is_some());
}

#[test]
fn rollback_mode_is_durable_when_a_reader_delays_wal_promotion() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("db");
    let conn = legacy(&db, 6);
    conn.busy_timeout(std::time::Duration::ZERO).unwrap();
    let reader = Connection::open(&db).unwrap();
    reader
        .execute_batch("BEGIN; SELECT * FROM ingest_files;")
        .unwrap();
    configure_journal(&conn, true).unwrap();
    let mode = || {
        conn.pragma_query_value(None, "journal_mode", |r| r.get::<_, String>(0))
            .unwrap()
    };
    let sync = || {
        conn.pragma_query_value(None, "synchronous", |r| r.get::<_, i32>(0))
            .unwrap()
    };
    assert_eq!(mode(), "delete");
    assert_eq!(sync(), 3);
    drop(reader);
    configure_journal(&conn, false).unwrap();
    assert_eq!(mode(), "wal");
    assert_eq!(sync(), 1);
}

#[test]
fn published_identity_and_sidecars_are_checked_without_following_links() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("copy.db");
    let file = private_file(&path).unwrap();
    check_file(&path, &file).unwrap();
    let side = dir.path().join("copy.db-wal");
    fs::write(&side, b"stale").unwrap();
    assert!(check_file(&path, &file).is_err());
    fs::remove_file(&side).unwrap();
    let moved = dir.path().join("original");
    fs::rename(&path, &moved).unwrap();
    symlink(&moved, &path).unwrap();
    assert!(check_file(&path, &file).is_err());
    fs::remove_file(&path).unwrap();
    let replacement = private_file(&path).unwrap();
    assert!(check_file(&path, &file).is_err());
    check_file(&path, &replacement).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn backup_drops_inherited_read_grants() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("db");
    drop(legacy(&db, 6));
    assert!(
        Command::new("/bin/chmod")
            .args(["+a", "everyone allow read,file_inherit,directory_inherit"])
            .arg(dir.path())
            .status()
            .unwrap()
            .success()
    );
    let acl = |path: &Path| {
        let output = Command::new("/bin/ls")
            .arg("-le")
            .arg(path)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    let probe = dir.path().join("probe");
    private_file(&probe).unwrap();
    let inherited = acl(&probe);
    assert!(inherited.contains("everyone") && inherited.contains("allow read"));
    let saved = open(&db).unwrap().1.unwrap();
    assert_eq!(saved.metadata().unwrap().mode() & 0o777, 0o600);
    assert!(!acl(&saved).contains("everyone"));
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
    assert_eq!(OpenIssue::classify(&result.unwrap_err()), OpenIssue::Access);
    assert_eq!(
        version(&Connection::open(&db).unwrap(), MIGRATIONS).unwrap(),
        6
    );
    assert!(copies(dir.path()).is_empty());
    assert!(open(&db).unwrap().1.is_some());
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
    if fault("hot-journal") {
        let c = Connection::open(&path).unwrap();
        c.execute_batch(
            "PRAGMA journal_mode=DELETE; PRAGMA cache_size=2; BEGIN IMMEDIATE;
             UPDATE ingest_files SET offset=999;
             CREATE TABLE spill(x BLOB); INSERT INTO spill VALUES(zeroblob(100000));",
        )
        .unwrap();
        // Leave uncommitted writes for SQLite's rollback recovery.
        std::process::exit(42);
    }
    let result = open(Path::new(&path));
    if fault("unconfirmed") || fault("late") {
        let err = result.unwrap_err();
        let receipt = err.downcast_ref::<BackupReceipt>().unwrap();
        let saved = match receipt {
            BackupReceipt::Unconfirmed(path) if fault("unconfirmed") => path,
            BackupReceipt::Upgraded(path) if fault("late") => path,
            other => panic!("wrong confirmation state: {other:?}"),
        };
        assert_eq!(offset(&Connection::open(saved).unwrap()), 123);
    } else if fault("invalid") || fault("full") {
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
    let alias = dir.path().join("alias");
    symlink(dir.path(), &alias).unwrap();
    let mut b = launch(&alias.join("db"), "normal").spawn().unwrap();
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
    let err = open(&db).unwrap_err();
    assert_eq!(OpenIssue::classify(&err), OpenIssue::Migration(4));
    let Some(BackupReceipt::Saved(path)) = err.downcast_ref::<BackupReceipt>() else {
        panic!("missing pre-commit backup location");
    };
    assert_eq!(
        path.canonicalize().unwrap(),
        copies(dir.path())[0].canonicalize().unwrap()
    );
    let c = Connection::open(&db).unwrap();
    assert_eq!(version(&c, MIGRATIONS).unwrap(), 1);
    assert_eq!(offset(&c), 123);
    assert_eq!(copies(dir.path()).len(), 1);
}

#[test]
fn errors_after_rename_and_after_commit_keep_the_right_receipt() {
    for stage in ["unconfirmed", "late"] {
        let dir = tempdir().unwrap();
        let db = dir.path().join("db");
        drop(legacy(&db, 6));
        assert!(launch(&db, stage).status().unwrap().success());
        let old = stage == "unconfirmed";
        let c = Connection::open(&db).unwrap();
        assert_eq!(version(&c, MIGRATIONS).unwrap(), if old { 6 } else { 7 });
        drop(c);
        let first = copies(dir.path()).pop().unwrap();
        let before = fs::read(&first).unwrap();
        assert_eq!(open(&db).unwrap().1.is_some(), old);
        assert_eq!(fs::read(&first).unwrap(), before);
        assert_eq!(copies(dir.path()).len(), 1 + usize::from(old));
    }
}

#[test]
fn direct_history_link_uses_the_targets_committed_wal_and_backup_folder() {
    let dir = tempdir().unwrap();
    let real = dir.path().join("data");
    fs::create_dir(&real).unwrap();
    let target = real.join("history");
    let alias = dir.path().join("db");
    let c = legacy(&target, 6);
    c.execute_batch("PRAGMA journal_mode=WAL; UPDATE ingest_files SET offset=777")
        .unwrap();
    symlink("data/history", &alias).unwrap();
    let misplaced = dir.path().join("db-wal");
    fs::write(&misplaced, b"ambiguous").unwrap();
    assert!(open(&alias).is_err());
    assert_eq!(fs::read(&misplaced).unwrap(), b"ambiguous");
    fs::remove_file(misplaced).unwrap();
    let (_, path) = open(&alias).unwrap();
    let path = path.unwrap();
    assert_eq!(path.parent().unwrap(), real.canonicalize().unwrap());
    assert_eq!(offset(&Connection::open(path).unwrap()), 777);
    assert!(open(&alias).unwrap().1.is_none());
    assert!(alias.is_symlink());
    assert!(!companions(&alias).unwrap());
}

#[test]
fn intermediate_wal_blocks_upgrade_until_reunited_with_its_database() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let middle = root.join("tree/b");
    let real = root.join("tree/c");
    fs::create_dir_all(&middle).unwrap();
    fs::create_dir(&real).unwrap();
    let alias = root.join("agentpulse.db");
    symlink("tree/b", root.join("route")).unwrap();
    symlink("route/history", &alias).unwrap();
    let link = middle.join("history");
    let target = real.join("history");
    let c = legacy(&link, 6);
    c.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
        .unwrap();
    c.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA wal_autocheckpoint=0; UPDATE ingest_files SET offset=777",
    )
    .unwrap();
    drop(c);
    fs::rename(&link, &target).unwrap();
    symlink("../c/history", &link).unwrap();
    let bare = root.join("bare");
    fs::copy(&target, &bare).unwrap();
    assert_eq!(offset(&Connection::open(bare).unwrap()), 123);

    let wal = middle.join("history-wal");
    let before = fs::read(&target).unwrap();
    let frames = fs::read(&wal).unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
    let mode = target.metadata().unwrap().mode();
    assert_eq!(
        OpenIssue::classify(&open(&alias).unwrap_err()),
        OpenIssue::Link
    );
    assert_eq!(fs::read(&target).unwrap(), before);
    assert_eq!(target.metadata().unwrap().mode(), mode);
    assert_eq!(fs::read(&wal).unwrap(), frames);
    assert!(!companions(&target).unwrap());
    assert!(copies(&real).is_empty());

    for name in ["history-wal", "history-shm"] {
        if middle.join(name).exists() {
            fs::rename(middle.join(name), real.join(name)).unwrap();
        }
    }
    let (live, saved) = open(&alias).unwrap();
    let saved = saved.unwrap();
    assert_eq!(saved.parent().unwrap(), real.canonicalize().unwrap());
    assert!(!companions(&saved).unwrap());
    let backup = connect(&saved, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_eq!(version(&backup, MIGRATIONS).unwrap(), 6);
    assert_eq!(version(&live, MIGRATIONS).unwrap(), 7);
    assert_eq!((offset(&backup), offset(&live)), (777, 777));
    assert!(alias.is_symlink() && link.is_symlink());
}

#[test]
fn chained_links_reject_intermediate_sidecars_and_cycles() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let alias = root.join("agentpulse.db");
    symlink("one", &alias).unwrap();
    symlink("two", root.join("one")).unwrap();
    symlink("real", root.join("two")).unwrap();
    drop(legacy(&root.join("real"), 6));
    for name in ["one-shm", "two-journal", "two-wal"] {
        let file = root.join(name);
        fs::write(&file, b"keep").unwrap();
        assert_eq!(
            OpenIssue::classify(&open(&alias).unwrap_err()),
            OpenIssue::Link
        );
        assert_eq!(fs::read(&file).unwrap(), b"keep");
        fs::remove_file(file).unwrap();
    }
    for target in ["real/", "real/.", "one"] {
        fs::remove_file(root.join("two")).unwrap();
        symlink(target, root.join("two")).unwrap();
        assert_eq!(
            OpenIssue::classify(&open(&alias).unwrap_err()),
            OpenIssue::Link
        );
    }
    assert!(copies(root).is_empty());
}

#[test]
fn linked_hidden_history_is_allowed_but_stages_and_backups_are_not() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let alias = root.join("agentpulse.db");
    let data = root.join(".agentpulse-data");
    fs::create_dir(&data).unwrap();
    drop(legacy(&data.join("history"), 6));
    symlink(".agentpulse-data/history", &alias).unwrap();
    let saved = open(&alias).unwrap().1.unwrap();
    assert_eq!(saved.parent().unwrap(), data.canonicalize().unwrap());
    assert!(open(&alias).unwrap().1.is_none());
    fs::remove_file(&alias).unwrap();

    let stage = root.join(".agentpulse-0123456789abcdef01234567.tmp");
    fs::create_dir(&stage).unwrap();
    let copy = stage.join("copy.db");
    fs::copy(&saved, &copy).unwrap();
    let preview = root.join(".agentpulse-abcdef0123456789abcdef01.tmp");
    fs::copy(&saved, &preview).unwrap();
    for path in [&copy, &saved, &preview] {
        let before = fs::read(path).unwrap();
        symlink(path, &alias).unwrap();
        assert_eq!(
            OpenIssue::classify(&open(&alias).unwrap_err()),
            OpenIssue::Link
        );
        assert_eq!(fs::read(path).unwrap(), before);
        fs::remove_file(&alias).unwrap();
    }
}

#[test]
fn read_only_history_cannot_accumulate_backups() {
    if uid() == 0 {
        return;
    }
    let dir = tempdir().unwrap();
    let db = dir.path().join("db");
    drop(legacy(&db, 6));
    fs::set_permissions(&db, fs::Permissions::from_mode(0o400)).unwrap();
    for _ in 0..2 {
        assert!(open(&db).is_err());
        assert!(copies(dir.path()).is_empty());
    }
    fs::set_permissions(&db, fs::Permissions::from_mode(0o600)).unwrap();
    assert!(open(&db).unwrap().1.is_some());
}

#[test]
fn standalone_check_rejects_wrong_length_and_damaged_index_page() {
    use std::os::unix::fs::FileExt;
    let dir = tempdir().unwrap();
    // Direct validation bypasses prepare(), which resolves aliases like macOS /var.
    let db = dir.path().canonicalize().unwrap().join("db");
    let c = legacy(&db, 6);
    let page: i64 = c
        .query_row(
            "SELECT rootpage FROM sqlite_schema WHERE name='usage_events_ts'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    let size: i64 = c
        .pragma_query_value(None, "page_size", |r| r.get(0))
        .unwrap();
    drop(c);
    fs::set_permissions(&db, fs::Permissions::from_mode(0o600)).unwrap();
    let file = OpenOptions::new().write(true).open(&db).unwrap();
    let bytes = file.metadata().unwrap().len();
    validate(&db, &file, 6, bytes).unwrap();
    assert!(validate(&db, &file, 6, bytes + 1).is_err());
    // Invalid b-tree page kind, with the schema, length and version still intact.
    file.write_all_at(&[0], ((page - 1) * size) as u64).unwrap();
    let err = validate(&db, &file, 6, bytes).unwrap_err();
    assert_eq!(OpenIssue::classify(&err), OpenIssue::Invalid);
    assert!(open(&db).is_err());
    assert!(copies(dir.path()).is_empty());
}

#[test]
fn a_lone_shared_memory_index_is_disposable_but_journals_are_preserved() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("db");
    fs::write(dir.path().join("db-shm"), []).unwrap();
    let journal = dir.path().join("db-journal");
    fs::write(&journal, b"keep").unwrap();
    assert_eq!(
        OpenIssue::classify(&open(&db).unwrap_err()),
        OpenIssue::Orphan
    );
    assert_eq!(fs::read(&journal).unwrap(), b"keep");
    fs::remove_file(journal).unwrap();
    assert!(open(&db).unwrap().1.is_none());
}

#[test]
fn linked_database_does_not_initialize_or_change_permissions_on_unrelated_files() {
    let dir = tempdir().unwrap();
    let other = dir.path().join("other");
    let link = dir.path().join("db");
    symlink(&other, &link).unwrap();
    assert!(open(&link).is_err());
    assert!(!other.exists());
    let foreign = Connection::open(&other).unwrap();
    foreign
        .execute_batch("CREATE TABLE other(id); PRAGMA user_version=6")
        .unwrap();
    drop(foreign);
    fs::set_permissions(&other, fs::Permissions::from_mode(0o644)).unwrap();
    let before = fs::read(&other).unwrap();
    assert!(open(&link).is_err());
    assert_eq!(fs::read(&other).unwrap(), before);
    assert_eq!(other.metadata().unwrap().mode() & 0o777, 0o644);
    assert!(copies(dir.path()).is_empty());
}

#[test]
fn an_empty_placeholder_cannot_discard_committed_wal() {
    recovery_set("wal", 777);
}

#[test]
fn an_empty_placeholder_cannot_discard_a_hot_journal() {
    recovery_set("journal", 123);
}

fn recovery_set(kind: &str, expected: i64) {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let target = root.join("history");
    let c = legacy(&target, 6);
    if kind == "wal" {
        c.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)
            .unwrap();
        c.execute_batch("PRAGMA journal_mode=WAL; UPDATE ingest_files SET offset=777")
            .unwrap();
        drop(c);
    } else {
        drop(c);
        assert_eq!(
            launch(&target, "hot-journal").status().unwrap().code(),
            Some(42)
        );
    }
    let companion = root.join(format!("history-{kind}"));
    let bytes = fs::read(&companion).unwrap();
    assert!(bytes.len() > 512);
    let original = root.join("original");
    fs::rename(&target, &original).unwrap();
    let link = root.join("db");
    symlink("history", &link).unwrap();
    for placeholder in [false, true] {
        if placeholder {
            fs::write(&target, []).unwrap();
            fs::set_permissions(&target, fs::Permissions::from_mode(0o644)).unwrap();
        }
        for path in [&target, &link] {
            assert_eq!(
                OpenIssue::classify(&open(path).unwrap_err()),
                OpenIssue::Orphan
            );
            assert_eq!(fs::read(&companion).unwrap(), bytes);
            assert_eq!(target.exists(), placeholder);
            if placeholder {
                assert_eq!(target.metadata().unwrap().len(), 0);
                assert_eq!(target.metadata().unwrap().mode() & 0o777, 0o644);
            }
            assert!(copies(root).is_empty());
        }
    }
    fs::remove_file(&target).unwrap();
    fs::rename(&original, &target).unwrap();
    let (live, saved) = open(&link).unwrap();
    assert_eq!(offset(&live), expected);
    let backup = connect(&saved.unwrap(), OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    assert_eq!(version(&backup, MIGRATIONS).unwrap(), 6);
    assert_eq!(offset(&backup), expected);
}

#[test]
fn empty_database_without_recovery_data_is_a_new_install() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("history");
    fs::write(&db, []).unwrap();
    assert!(open(&db).unwrap().1.is_none());
    assert!(copies(dir.path()).is_empty());
}

#[test]
fn database_link_walk_is_bounded() {
    let dir = tempdir().unwrap();
    let path = |i: i32| dir.path().join(i.to_string());
    drop(legacy(&path(0), 6));
    for i in 1..=41 {
        symlink((i - 1).to_string(), path(i)).unwrap();
    }
    assert_eq!(
        OpenIssue::classify(&open(&path(41)).unwrap_err()),
        OpenIssue::Link
    );
    assert!(copies(dir.path()).is_empty());
    assert!(open(&path(40)).unwrap().1.is_some());
}
