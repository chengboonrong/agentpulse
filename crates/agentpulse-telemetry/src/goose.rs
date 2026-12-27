//! Goose v1.64.0, schema 18. Read only the dedicated usage ledger after
//! checkpoint. See docs/telemetry-spec.md for writer and migration evidence.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use agentpulse_core::{
    AgentAdapter, FileCursor, FileIdentity, LiveSession, PollBatch, Provider, SessionDelta,
    TokenUsage, UsageEvent,
};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use rusqlite::{Connection, OpenFlags, Row, limits::Limit};

use crate::tail::identity_of;

const CURSOR: &str = "goose:usage_ledger";
const ROWS: i64 = 512;
const SCHEMA_RETRY: Duration = Duration::from_secs(60);
const UNSUPPORTED: &str = "Unsupported Goose usage schema";

#[derive(Clone, Copy, PartialEq)]
struct Stamp {
    identity: FileIdentity,
    modified: SystemTime,
    len: u64,
}

pub struct GooseAdapter {
    db: PathBuf,
    last: Option<(Stamp, u64)>,
    unsupported: Option<(Stamp, Instant)>,
}

impl GooseAdapter {
    pub fn new(db: PathBuf) -> Self {
        Self {
            db,
            last: None,
            unsupported: None,
        }
    }

    pub fn default_root() -> Option<PathBuf> {
        let absolute = |key| {
            std::env::var_os(key)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        let data = absolute("GOOSE_PATH_ROOT")
            .map(|r| r.join("data"))
            .or_else(|| {
                absolute("XDG_DATA_HOME")
                    .or_else(|| absolute("HOME").map(|p| p.join(".local/share")))
                    .map(|p| p.join("goose"))
            })?;
        Some(data.join("sessions/sessions.db"))
    }

    pub fn detected() -> bool {
        Self::default_root().is_some_and(|db| stamp(&db).is_some())
    }
}

fn stamp(db: &Path) -> Option<Stamp> {
    if !db.is_absolute()
        || !db
            .components()
            .all(|c| matches!(c, Component::RootDir | Component::Normal(_)))
    {
        return None;
    }
    let mut path = PathBuf::new();
    for c in db.parent()?.components() {
        path.push(c);
        if !fs::symlink_metadata(&path).ok()?.is_dir() {
            return None;
        }
    }
    let meta = fs::symlink_metadata(db).ok()?;
    if !meta.is_file() || meta.nlink() != 1 {
        return None;
    }
    Some(Stamp {
        identity: identity_of(&meta),
        modified: meta.modified().ok()?,
        len: meta.len(),
    })
}

// Even a read-only SQLite connection can create or change WAL sidecars.
// Immutable bypasses them, so only accept a stable, sidecar-free main file.
fn has_sidecars(db: &Path) -> bool {
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut sidecar = db.as_os_str().to_owned();
        sidecar.push(suffix);
        if !matches!(fs::symlink_metadata(sidecar), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
        {
            return true;
        }
    }
    false
}

fn open(db: &Path) -> anyhow::Result<Connection> {
    let path = db.to_str().ok_or_else(|| anyhow::anyhow!("invalid path"))?;
    let uri = format!(
        "file:{}?immutable=1",
        utf8_percent_encode(path, const { &NON_ALPHANUMERIC.remove(b'/') })
    );
    let conn = Connection::open_with_flags(
        uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    conn.busy_timeout(Duration::ZERO)?;
    conn.set_limit(Limit::SQLITE_LIMIT_LENGTH, 65536)?;
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON; PRAGMA cache_size=-512;")?;
    Ok(conn)
}

fn supported(conn: &Connection) -> rusqlite::Result<bool> {
    // Reject views, virtual tables and generated columns before querying any
    // values. INTEGER primary keys keep version and cursor lookups indexed.
    for (table, key) in [("schema_version", "version"), ("usage_ledger", "id")] {
        let valid: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM main.sqlite_schema
              WHERE type='table' AND name=?1 AND rootpage>0)
             AND EXISTS(SELECT 1 FROM pragma_table_xinfo(?1)
              WHERE name=?2 AND type='INTEGER' AND pk=1)
             AND NOT EXISTS(SELECT 1 FROM pragma_table_xinfo(?1)
              WHERE hidden<>0 OR pk>1)",
            [table, key],
            |r| r.get(0),
        )?;
        if !valid {
            return Ok(false);
        }
    }
    let version: i64 =
        conn.query_row("SELECT max(version) FROM schema_version", [], |r| r.get(0))?;
    Ok(version == 18)
}

fn event(row: &Row<'_>, id: i64, now: i64) -> Option<UsageEvent> {
    let sid = row.get_ref(1).ok()?.as_str().ok()?;
    if !(10..=18).contains(&sid.len()) {
        return None;
    }
    let (day, n) = sid.split_once('_')?;
    if day.len() != 8
        || !day.bytes().all(|b| b.is_ascii_digit())
        || !(1..=9).contains(&n.len())
        || n.starts_with('0')
        || !n.bytes().all(|b| b.is_ascii_digit())
        || chrono::NaiveDate::parse_from_str(day, "%Y%m%d").is_err()
    {
        return None;
    }
    let seconds: i64 = row.get(2).ok()?;
    if !(1..=now).contains(&seconds) || !row.get::<_, bool>(3).ok()? {
        return None;
    }
    let input: u32 = row.get(4).ok()?;
    let output: u32 = row.get(5).ok()?;
    let total = input.checked_add(output)?;
    let reported: Option<u32> = row.get(6).ok()?;
    let read = row.get::<_, Option<u32>>(7).ok()?.unwrap_or_default();
    let write = row.get::<_, Option<u32>>(8).ok()?.unwrap_or_default();
    if total == 0 || reported.is_some_and(|v| v != total) || read.checked_add(write)? > input {
        return None;
    }
    Some(UsageEvent {
        event_id: format!("{sid}:{seconds}:{id}"),
        session_id: sid.into(),
        ts_ms: seconds * 1000,
        model: String::new(),
        usage: TokenUsage {
            // Cache writes have no TTL. Keep them in inclusive input.
            input: (input - read).into(),
            output: output.into(),
            cache_read: read.into(),
            ..Default::default()
        },
        fast: false,
        us_inference: false,
        unknown_tier: true,
        recorded_usd: None,
    })
}

fn read(db: &Path, mut after: i64, batch: &mut PollBatch) -> anyhow::Result<Option<u64>> {
    let conn = open(db)?;
    if !supported(&conn)? {
        return Ok(None);
    }
    // Rewind after deletion or truncation. Storage deduplicates replays.
    if after > 0
        && !conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM usage_ledger WHERE id=?1)",
            [after],
            |r| r.get::<_, bool>(0),
        )?
    {
        after = 0;
    }
    // Budget *raw* rows so even a long run of invalid or carried rows advances
    // in bounded steps. SQLite returns only a flag for model and source.
    let mut stmt = conn.prepare(
        "SELECT id, session_id, created_timestamp,
                typeof(model)='text' AND (cost_source IS NULL OR cost_source IN ('estimated','provider_reported'))
                    AND is_compaction IN (0,1),
                input_tokens, output_tokens, total_tokens, cache_read_tokens, cache_write_tokens
           FROM usage_ledger WHERE id > ?1 ORDER BY id LIMIT ?2")?;
    let mut rows = stmt.query((after, ROWS))?;
    let now = chrono::Utc::now().timestamp();
    let mut sessions = BTreeMap::<String, Vec<i64>>::new();
    let mut count = 0;
    while let Some(row) = rows.next()? {
        let id = row.get::<_, i64>(0)?;
        after = id;
        count += 1;
        if let Some(e) = event(row, id, now) {
            sessions
                .entry(e.session_id.clone())
                .or_default()
                .push(e.ts_ms);
            batch.events.push(e);
        }
    }
    batch.more = count == ROWS;
    for (session_id, mut timestamps_ms) in sessions {
        timestamps_ms.sort_unstable();
        batch.sessions.push(SessionDelta {
            session_id,
            timestamps_ms,
            ..Default::default()
        });
    }
    Ok(Some(after as u64))
}

impl AgentAdapter for GooseAdapter {
    fn provider(&self) -> Provider {
        Provider::Goose
    }

    fn live_sessions(&self) -> anyhow::Result<Vec<LiveSession>> {
        Ok(vec![])
    }

    fn poll(&mut self, offsets: &HashMap<String, FileCursor>, _: i64) -> anyhow::Result<PollBatch> {
        let empty = || PollBatch {
            provider: Provider::Goose,
            files: vec![],
            sessions: vec![],
            events: vec![],
            more: false,
            rate_limits: None,
        };
        let Some(before) = stamp(&self.db) else {
            self.unsupported = None;
            return Ok(empty());
        };
        // Keep reporting the mismatch while backing off. Never cache an I/O
        // failure or advance the committed cursor past a pending page.
        let busy = has_sidecars(&self.db);
        if self
            .unsupported
            .is_some_and(|(s, at)| s == before && (busy || at.elapsed() < SCHEMA_RETRY))
        {
            anyhow::bail!(UNSUPPORTED);
        }
        self.unsupported = None;
        if busy {
            return Ok(empty());
        }
        let cursor = offsets
            .get(CURSOR)
            .filter(|c| c.identity == Some(before.identity));
        let after = cursor.map_or(0, |c| c.offset);
        if self.last == Some((before, after)) {
            return Ok(empty());
        }
        let mut batch = empty();
        let result = read(&self.db, i64::try_from(after).unwrap_or(0), &mut batch);
        if stamp(&self.db) != Some(before) || has_sidecars(&self.db) {
            return Ok(empty());
        }
        // Never include SQLite diagnostics, file paths or schema text in errors.
        let Some(next) =
            result.map_err(|_| anyhow::anyhow!("Unreadable or unsupported Goose usage ledger"))?
        else {
            self.last = None;
            self.unsupported = Some((before, Instant::now()));
            anyhow::bail!(UNSUPPORTED);
        };
        if after != next {
            batch.files.push(FileCursor {
                path: CURSOR.into(),
                offset: next,
                identity: Some(before.identity),
            });
        }
        self.last = (!batch.more).then_some((before, next));
        Ok(batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_schema_errors_back_off_but_read_errors_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().canonicalize().unwrap().join("sessions.db");
        let mut adapter = GooseAdapter::new(db.clone());
        let offsets = HashMap::new();
        fs::write(&db, b"invalid database").unwrap();
        assert!(adapter.poll(&offsets, 0).is_err());
        assert!(adapter.unsupported.is_none());

        fs::remove_file(&db).unwrap();
        Connection::open(&db)
            .unwrap()
            .execute_batch(
                "CREATE TABLE schema_version(version INTEGER PRIMARY KEY);
                 INSERT INTO schema_version VALUES (19);
                 CREATE TABLE usage_ledger(id INTEGER PRIMARY KEY);",
            )
            .unwrap();
        assert_eq!(
            adapter.poll(&offsets, 0).unwrap_err().to_string(),
            UNSUPPORTED
        );
        let (s, first) = adapter.unsupported.unwrap();
        assert_eq!(
            adapter.poll(&offsets, 0).unwrap_err().to_string(),
            UNSUPPORTED
        );
        assert_eq!(adapter.unsupported.unwrap().1, first, "no new read");

        let expired = first - SCHEMA_RETRY;
        adapter.unsupported = Some((s, expired));
        let wal = db.with_file_name("sessions.db-wal");
        fs::write(&wal, []).unwrap();
        assert!(adapter.poll(&offsets, 0).is_err());
        assert_eq!(
            adapter.unsupported.unwrap().1,
            expired,
            "writer still active"
        );
        fs::remove_file(wal).unwrap();
        assert!(adapter.poll(&offsets, 0).is_err());
        assert_ne!(adapter.unsupported.unwrap().1, expired, "retried");
    }
}
