//! Synthetic databases only. No installed client or process lookup.
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use agentpulse_core::{AgentAdapter, Provider, TokenUsage};
use agentpulse_storage::Store;
use agentpulse_telemetry::GooseAdapter;
use rusqlite::Connection;

const SCHEMA: &str = "
    CREATE TABLE schema_version(version INTEGER PRIMARY KEY, applied_at TIMESTAMP DEFAULT CURRENT_TIMESTAMP);
    INSERT INTO schema_version(version) VALUES (15),(16),(17),(18);
    CREATE TABLE sessions(id TEXT PRIMARY KEY, name TEXT, working_dir TEXT, extension_data TEXT,
        parent_session_id TEXT, total_tokens INTEGER, accumulated_total_tokens INTEGER);
    INSERT INTO sessions VALUES
        ('20261001_1','PRIVATE','PRIVATE','PRIVATE',NULL,1000,8000),
        ('20261001_2','PRIVATE','PRIVATE','PRIVATE','20261001_1',1000,8000),
        ('PRIVATE','PRIVATE','PRIVATE','PRIVATE',NULL,1000,8000);
    CREATE TABLE messages(content TEXT, role TEXT, metadata TEXT);
    INSERT INTO messages VALUES ('PRIVATE','PRIVATE','PRIVATE');
    CREATE TABLE usage_ledger(
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
        created_timestamp INTEGER NOT NULL, model TEXT,
        input_tokens INTEGER, output_tokens INTEGER, total_tokens INTEGER,
        cache_read_tokens INTEGER, cache_write_tokens INTEGER,
        cost REAL, cost_source TEXT, is_compaction INTEGER DEFAULT 0
    );";
const FIRST: &str = "INSERT INTO usage_ledger VALUES
    (1,'20261001_1',1790812800,'PRIVATE',100,20,120,30,10,4.5,'estimated',0);";

fn fixture() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().canonicalize().unwrap().join("sessions ?#%&.db");
    Connection::open(&db)
        .unwrap()
        .execute_batch(SCHEMA)
        .unwrap();
    (dir, db)
}

fn write(db: &Path, sql: &str) {
    Connection::open(db).unwrap().execute_batch(sql).unwrap();
}

const G: Provider = Provider::Goose;

#[test]
fn ledger_only_survives_replay_restart_resume_compaction_and_copied_history() {
    let (dir, db) = fixture();
    write(&db, FIRST);
    let history = dir.path().join("history.db");
    let mut store = Store::open(&history).unwrap();
    let mut a = GooseAdapter::new(db.clone());
    let first = a.poll(&Default::default(), 0).unwrap();
    assert!(a.live_sessions().unwrap().is_empty());
    assert_eq!(first.events.len(), 1);
    let e = &first.events[0];
    assert_eq!(
        e.usage,
        TokenUsage {
            input: 70,
            output: 20,
            cache_read: 30,
            ..Default::default()
        }
    );
    assert!(e.unknown_tier && e.recorded_usd.is_none());
    assert_eq!(e.ts_ms, 1790812800000);
    assert!(!format!("{first:?}").contains("PRIVATE"));
    assert_eq!(
        a.poll(&Default::default(), 0).unwrap(),
        first,
        "uncommitted cursor"
    );
    store.apply(&first, &|_| None).unwrap();
    store.apply(&first, &|_| None).unwrap();
    assert!(a.poll(&store.offsets().unwrap(), 0).unwrap().is_empty());
    drop(store);
    let mut store = Store::open(&history).unwrap();
    let mut a = GooseAdapter::new(db.clone());
    assert!(a.poll(&store.offsets().unwrap(), 0).unwrap().is_empty());

    write(
        &db,
        "UPDATE sessions SET total_tokens=0, accumulated_total_tokens=0;
        INSERT INTO usage_ledger VALUES
        (2,'20261001_1',1790812800,'PRIVATE',100,20,120,30,10,4.5,'estimated',0),
        (3,'20261001_1',1790899200,'PRIVATE',10,2,NULL,NULL,NULL,NULL,NULL,1),
        (4,'20261001_2',1790899200,NULL,1000,5,1005,NULL,NULL,NULL,'carried_forward',0),
        (5,'20261001_2',1790899201,'PRIVATE',10,1,11,NULL,NULL,12,'provider_reported',0);",
    );
    let next = a.poll(&store.offsets().unwrap(), 0).unwrap();
    assert_eq!(next.events.len(), 3);
    store.apply(&next, &|_| None).unwrap();
    // Replace the database with a copy. Replay the ledger without duplicating usage.
    let copy = db.with_extension("copy");
    fs::copy(&db, &copy).unwrap();
    fs::rename(copy, &db).unwrap();
    let replay = a.poll(&store.offsets().unwrap(), 0).unwrap();
    assert_eq!(replay.events.len(), 4);
    store.apply(&replay, &|_| None).unwrap();
    let totals = store.totals_by_provider(0).unwrap();
    assert_eq!(totals[&G].tokens.total(), 263);
    assert_eq!(totals[&G].sessions, 2);
    assert_eq!(
        store.totals_by_provider(1790899200000).unwrap()[&G]
            .tokens
            .total(),
        23
    );
    assert_eq!(store.daily_usage(G, 0, i64::MAX).unwrap().len(), 2);
    assert!(store.session_requests(G, "20261001_1").unwrap().is_empty());
    assert!(store.lanes_since(G, 0).unwrap().is_empty());
    assert!(
        store
            .sessions_since(G, 0)
            .unwrap()
            .iter()
            .all(|s| s.active_ms == 0 && s.model.is_none() && s.project_path.is_none())
    );

    write(&db,"DELETE FROM usage_ledger;
        INSERT INTO usage_ledger VALUES (1,'20261001_1',1790899202,'PRIVATE',1,2,3,NULL,NULL,NULL,NULL,0);");
    let reset = a.poll(&store.offsets().unwrap(), 0).unwrap();
    store.apply(&reset, &|_| None).unwrap();
    assert_eq!(store.totals_by_provider(0).unwrap()[&G].tokens.total(), 266);
}

#[test]
fn protected_tables_need_never_be_read() {
    let (_dir, db) = fixture();
    write(&db, FIRST);
    // These views fail even to prepare. A query touching either must fail.
    write(
        &db,
        "ALTER TABLE messages RENAME TO stored_messages;
        ALTER TABLE sessions RENAME TO stored_sessions;
        CREATE VIEW messages AS SELECT * FROM inaccessible_content;
        CREATE VIEW sessions AS SELECT * FROM inaccessible_titles;",
    );
    let conn = Connection::open(&db).unwrap();
    assert!(conn.prepare("SELECT * FROM messages").is_err());
    assert!(conn.prepare("SELECT * FROM sessions").is_err());
    drop(conn);
    let b = GooseAdapter::new(db).poll(&Default::default(), 0).unwrap();
    assert_eq!(b.events.len(), 1);
    assert_eq!(b.events[0].usage.total(), 120);
}

#[test]
fn ambiguous_rows_never_fall_back_to_context_or_accumulated_totals() {
    let (_dir, db) = fixture();
    write(
        &db,
        "INSERT INTO usage_ledger VALUES
        (1,'20261001_1',1790812800,'PRIVATE',100,1,101,10,100,NULL,NULL,0),
        (2,'PRIVATE',1790812800,'PRIVATE',1,1,2,NULL,NULL,NULL,NULL,0),
        (3,'20261001_1',1790812800,'PRIVATE',1,1,2,NULL,NULL,NULL,'carried_forward',0),
        (4,'20261001_1',1790812800,NULL,1,1,2,NULL,NULL,NULL,NULL,0),
        (5,'20261001_1',1790812800,'PRIVATE',1,1,3,NULL,NULL,NULL,NULL,0),
        (6,'20261001_1',1790812800,'PRIVATE',NULL,1,1,NULL,NULL,NULL,NULL,0),
        (7,'20261001_1',1790812800,'PRIVATE',-1,2,1,NULL,NULL,NULL,NULL,0),
        (8,'20261001_1',1790812800000,'PRIVATE',1,1,2,NULL,NULL,NULL,NULL,0),
        (9,'20261001_1',1790812800,'PRIVATE',1,1,2,NULL,NULL,NULL,'unknown',0),
        (10,'20261001_1',1790812800,'PRIVATE',9223372036854775807,1,NULL,NULL,NULL,NULL,NULL,0),
        (11,'20261001_1',1790812800,'PRIVATE','PRIVATE',1,2,NULL,NULL,NULL,NULL,0);",
    );
    let batch = GooseAdapter::new(db).poll(&Default::default(), 0).unwrap();
    assert!(batch.events.is_empty() && batch.sessions.is_empty());
    assert_eq!(batch.files[0].offset, 11);
}

#[test]
fn bounded_pages_advance_even_with_only_invalid_rows() {
    let (_dir, db) = fixture();
    write(
        &db,
        "WITH RECURSIVE ids(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM ids WHERE i<513)
        INSERT INTO usage_ledger(id,session_id,created_timestamp,model,input_tokens,output_tokens)
        SELECT i,'20261001_1',1790812800,'PRIVATE',i,1 FROM ids;
        UPDATE usage_ledger SET model=NULL WHERE id<=512;",
    );
    let mut a = GooseAdapter::new(db.clone());
    let b = a.poll(&Default::default(), 0).unwrap();
    assert!(b.more && b.events.is_empty());
    let mut store = Store::open_in_memory().unwrap();
    store.apply(&b, &|_| None).unwrap();
    // A schema change between pages must not consume or lose the pending row.
    write(&db, "INSERT INTO schema_version(version) VALUES (19)");
    let offsets = store.offsets().unwrap();
    for _ in 0..2 {
        assert!(a.poll(&offsets, 0).is_err());
    }
    write(&db, "DELETE FROM schema_version WHERE version=19");
    let b = a.poll(&store.offsets().unwrap(), 0).unwrap();
    assert!(!b.more);
    assert_eq!(b.events[0].usage.total(), 514);
}

#[test]
fn wait_for_wal_and_rollback_journal_without_touching_any_source_file() {
    let (_dir, db) = fixture();
    let conn = Connection::open(&db).unwrap();
    let mut a = GooseAdapter::new(db.clone());
    conn.execute_batch("BEGIN EXCLUSIVE").unwrap();
    conn.execute_batch(FIRST).unwrap();
    assert!(a.poll(&Default::default(), 0).unwrap().is_empty());
    conn.execute_batch("ROLLBACK; PRAGMA journal_mode=WAL;")
        .unwrap();
    conn.execute_batch(FIRST).unwrap();
    let snapshot = || {
        let mut files = fs::read_dir(db.parent().unwrap())
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                (
                    entry.file_name(),
                    entry.metadata().unwrap().modified().unwrap(),
                    fs::read(entry.path()).unwrap(),
                )
            })
            .collect::<Vec<_>>();
        files.sort();
        files
    };
    let open = snapshot();
    assert_eq!(open.len(), 3);
    assert!(a.poll(&Default::default(), 0).unwrap().is_empty());
    assert_eq!(snapshot(), open);
    drop(conn);
    let closed = snapshot();
    assert_eq!(closed.len(), 1);
    assert_eq!(a.poll(&Default::default(), 0).unwrap().events.len(), 1);
    assert_eq!(snapshot(), closed);
}

#[test]
fn absent_linked_and_unrecognized_sources_are_never_imported() {
    let (_dir, db) = fixture();
    write(&db, FIRST);
    let link = db.with_extension("link");
    let poll = |p| GooseAdapter::new(p).poll(&Default::default(), 0);
    assert!(poll(link.clone()).unwrap().is_empty());
    assert!(!link.exists());
    symlink(&db, &link).unwrap();
    assert!(poll(link).unwrap().is_empty());
    let parent = db.with_extension("dir");
    symlink(db.parent().unwrap(), &parent).unwrap();
    assert!(
        poll(parent.join(db.file_name().unwrap()))
            .unwrap()
            .is_empty()
    );
    write(&db, "INSERT INTO schema_version(version) VALUES(19)");
    assert!(poll(db.clone()).is_err());
    write(
        &db,
        "DELETE FROM schema_version WHERE version=19;
        ALTER TABLE usage_ledger RENAME TO private;
        CREATE VIEW usage_ledger AS SELECT * FROM private;",
    );
    assert!(poll(db.clone()).is_err());
    fs::write(&db, "PRIVATE").unwrap();
    let err = poll(db).unwrap_err();
    assert_eq!(
        format!("{err:#}"),
        "Unreadable or unsupported Goose usage ledger"
    );
}
