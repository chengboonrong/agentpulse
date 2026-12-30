//! SQLite store for session metadata and token usage. Never prompts, code or
//! secrets: adapters do not pass any.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::AddAssign;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::Path;

use agentpulse_core::{
    ACTIVE_GAP_MS, FileCursor, PollBatch, ProcessIdentity, Provider, RecordedCost, TokenUsage,
    UsageEvent, fold_active,
};
use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;

const MIGRATIONS: &[&str] = &[
    "
CREATE TABLE sessions (
  provider TEXT NOT NULL, session_id TEXT NOT NULL,
  project_path TEXT, model TEXT,
  started_at INTEGER, last_activity_at INTEGER,
  active_ms INTEGER NOT NULL DEFAULT 0,
  last_error INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (provider, session_id)
);
CREATE TABLE usage_events (
  provider TEXT NOT NULL, event_id TEXT NOT NULL,
  session_id TEXT NOT NULL, model TEXT NOT NULL, ts INTEGER NOT NULL,
  input INTEGER NOT NULL, output INTEGER NOT NULL,
  cache_write_5m INTEGER NOT NULL, cache_write_1h INTEGER NOT NULL, cache_read INTEGER NOT NULL,
  cost_usd REAL,
  PRIMARY KEY (provider, event_id)
);
CREATE INDEX usage_events_session ON usage_events (provider, session_id);
CREATE INDEX usage_events_ts ON usage_events (ts);
CREATE TABLE ingest_files (path TEXT PRIMARY KEY, offset INTEGER NOT NULL);
",
    "
ALTER TABLE sessions ADD COLUMN recorded_cost_usd REAL;
ALTER TABLE sessions ADD COLUMN recorded_cost_as_of INTEGER;
ALTER TABLE sessions ADD COLUMN recorded_cost_unknown_models INTEGER;
-- Re-read transcripts so cost records already passed over are picked up.
-- Everything else in them upserts idempotently.
DELETE FROM ingest_files;
",
    // Per-provider time ranges (daily usage, lanes, first event) without
    // scanning the provider's whole history.
    "CREATE INDEX IF NOT EXISTS usage_events_provider_ts ON usage_events (provider, ts);",
    // Processes each agent started, so orphans keep their warn/clean clock
    // across restarts, and a short log of what was ended.
    "
CREATE TABLE tracked_processes (
  pid INTEGER NOT NULL, start_time_s INTEGER NOT NULL,
  root_pid INTEGER NOT NULL, root_start_s INTEGER NOT NULL,
  provider TEXT NOT NULL, session_id TEXT NOT NULL, name TEXT NOT NULL,
  ended_at_ms INTEGER, warned_at_ms INTEGER, term_sent_at_ms INTEGER,
  kept INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (pid, start_time_s));
CREATE TABLE cleanup_log (
  id INTEGER PRIMARY KEY, at_ms INTEGER NOT NULL, name TEXT NOT NULL,
  provider TEXT, session_id TEXT, rss_bytes INTEGER NOT NULL, automatic INTEGER NOT NULL);
",
    "ALTER TABLE ingest_files ADD COLUMN birth INTEGER;
     ALTER TABLE ingest_files ADD COLUMN ino INTEGER;",
    // Forks share shutdown IDs, but each branch needs its own raw predecessors.
    "CREATE TABLE copilot_snapshots (
        session_id TEXT NOT NULL, event_id TEXT NOT NULL, ts INTEGER NOT NULL,
        input INTEGER NOT NULL, output INTEGER NOT NULL, cache_read INTEGER NOT NULL,
        PRIMARY KEY (session_id, event_id)
     );
     CREATE INDEX copilot_order ON copilot_snapshots (session_id, ts, event_id);",
    // NULL flags mean this version has never seen the original request.
    // Keep the historical input column intact. Codex writes are a subset
    // of that column, split out when reconstructing disjoint token buckets.
    "ALTER TABLE usage_events ADD COLUMN price_flags INTEGER;
     ALTER TABLE usage_events ADD COLUMN cache_write_30m INTEGER NOT NULL DEFAULT 0;
     ALTER TABLE ingest_files ADD COLUMN prices_checked INTEGER;",
];

fn price_flags(e: &UsageEvent) -> u8 {
    u8::from(e.fast) | (u8::from(e.us_inference) << 1) | (u8::from(e.unknown_tier) << 2)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TrackedProcess {
    pub process: ProcessIdentity,
    pub root: ProcessIdentity,
    pub provider: Provider,
    pub session_id: String,
    pub name: String,
    pub ended_at_ms: Option<i64>,
    pub warned_at_ms: Option<i64>,
    pub term_sent_at_ms: Option<i64>,
    pub kept: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CleanupLogEntry {
    pub at_ms: i64,
    pub name: String,
    pub provider: Option<Provider>,
    pub session_id: Option<String>,
    pub rss_bytes: u64,
    pub automatic: bool,
}

const CLEANUP_LOG_KEEP: i64 = 100;

const USAGE_BREAKDOWN_SQL: &str = "WITH events AS (
                SELECT e.model, s.project_path,
                    e.input + e.output + e.cache_write_5m + e.cache_write_1h + e.cache_read AS tokens,
                    e.cost_usd
                FROM usage_events e
                LEFT JOIN sessions s ON s.provider = e.provider AND s.session_id = e.session_id
                WHERE e.provider = ?1 AND e.ts >= ?2 AND e.ts < ?3
            )
            SELECT 0, model, SUM(tokens), COALESCE(SUM(cost_usd), 0.0), COUNT(*) - COUNT(cost_usd)
            FROM events GROUP BY model
            UNION ALL
            SELECT 1, project_path, SUM(tokens), COALESCE(SUM(cost_usd), 0.0), COUNT(*) - COUNT(cost_usd)
            FROM events GROUP BY project_path";

const DAILY_USAGE_SQL: &str = "SELECT date(ts / 1000, 'unixepoch', 'localtime') AS day,
        COALESCE(SUM(cost_usd), 0.0), COUNT(cost_usd), COUNT(*) - COUNT(cost_usd),
        SUM(input - cache_write_30m), SUM(cache_write_5m + cache_write_1h + cache_write_30m), SUM(cache_read)
    FROM usage_events WHERE provider = ?1 AND ts >= ?2 AND ts < ?3
    GROUP BY day ORDER BY day";
const TOTALS_SQL: &str = "SELECT SUM(input - cache_write_30m), SUM(output),
        SUM(cache_write_5m), SUM(cache_write_1h), SUM(cache_read),
        COALESCE(SUM(cost_usd), 0.0), COUNT(cost_usd),
        COUNT(*) - COUNT(cost_usd), COUNT(DISTINCT session_id), SUM(cache_write_30m)
    FROM usage_events WHERE provider = ?1 AND ts >= ?2 GROUP BY provider";
const FIRST_EVENT_SQL: &str = "SELECT MIN(ts) FROM usage_events WHERE provider = ?1";
const LANES_SQL: &str = "SELECT e.session_id, s.project_path, e.ts FROM usage_events e
    LEFT JOIN sessions s ON s.provider = e.provider AND s.session_id = e.session_id
    WHERE e.provider = ?1 AND e.ts >= ?2
    ORDER BY e.session_id, e.ts";

#[derive(Clone, Debug, PartialEq)]
pub struct SessionRow {
    pub session_id: String,
    pub project_path: Option<String>,
    pub model: Option<String>,
    pub started_at_ms: Option<i64>,
    pub last_activity_at_ms: Option<i64>,
    pub active_ms: u64,
    pub last_error: bool,
    pub tokens: TokenUsage,
    /// Sum over priced events.
    pub cost_usd: f64,
    pub priced_events: u64,
    pub unpriced_events: u64,
    /// The agent's own latest cost record for the session.
    pub recorded_cost: Option<RecordedCost>,
}

/// A local Usage dimension; project keys are full paths and must not be exported.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsageGroup {
    pub key: Option<String>,
    pub tokens: u64,
    pub cost_usd: f64,
    pub unpriced_events: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UsageBreakdown {
    pub models: Vec<UsageGroup>,
    pub projects: Vec<UsageGroup>,
}

impl UsageBreakdown {
    /// Combine cached ranges/providers, retaining full keys and ranking by tokens.
    pub fn merge(parts: impl IntoIterator<Item = Self>) -> Self {
        let mut models = BTreeMap::<Option<String>, UsageGroup>::new();
        let mut projects = BTreeMap::<Option<String>, UsageGroup>::new();
        for part in parts {
            for (map, rows) in [(&mut models, part.models), (&mut projects, part.projects)] {
                for row in rows {
                    let sum = map.entry(row.key.clone()).or_insert_with(|| UsageGroup {
                        key: row.key.clone(),
                        ..Default::default()
                    });
                    sum.tokens += row.tokens;
                    sum.cost_usd += row.cost_usd;
                    sum.unpriced_events += row.unpriced_events;
                }
            }
        }
        let rank = |map: BTreeMap<_, UsageGroup>| {
            let mut rows: Vec<_> = map.into_values().collect();
            rows.sort_by(|a, b| b.tokens.cmp(&a.tokens).then_with(|| a.key.cmp(&b.key)));
            rows
        };
        Self {
            models: rank(models),
            projects: rank(projects),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Totals {
    pub tokens: TokenUsage,
    pub cost_usd: f64,
    pub priced_events: u64,
    pub unpriced_events: u64,
    pub sessions: u64,
}

impl AddAssign<&Totals> for Totals {
    fn add_assign(&mut self, o: &Totals) {
        self.tokens += o.tokens;
        self.cost_usd += o.cost_usd;
        self.priced_events += o.priced_events;
        self.unpriced_events += o.unpriced_events;
        self.sessions += o.sessions;
    }
}

/// One provider's usage on one local calendar day.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct DayUsage {
    /// Local date, `YYYY-MM-DD`.
    pub day: String,
    /// Sum over priced events.
    pub cost_usd: f64,
    pub priced_events: u64,
    pub unpriced_events: u64,
    pub input: u64,
    /// All cache-write buckets.
    pub cache_write: u64,
    pub cache_read: u64,
}

/// Cache use of one provider's priced events of one model (cost known, so
/// model and tier priced), and how many cache-using events were unpriced.
#[derive(Clone, Debug, PartialEq)]
pub struct ModelCacheReads {
    pub provider: Provider,
    pub model: String,
    pub cache_read: u64,
    pub cache_write_5m: u64,
    pub cache_write_30m: u64,
    pub cache_write_1h: u64,
    /// Priced events with any cache read or write.
    pub events: u64,
    /// Unpriced events with any cache read or write, left out of the sums.
    pub unpriced_events: u64,
}

/// One session's usage events in a time range, folded into runs.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lane {
    pub session_id: String,
    pub project_path: Option<String>,
    /// `(first, last)` event time of each run of events at most
    /// [`ACTIVE_GAP_MS`] apart, oldest first. A lone event is `(t, t)`.
    pub runs: Vec<(i64, i64)>,
}

/// One API response of a session.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Request {
    pub ts_ms: i64,
    pub model: String,
    /// Input, cache writes and cache reads: the context sent.
    pub prompt_tokens: u64,
    /// None when unpriced.
    pub cost_usd: Option<f64>,
}

/// A finite pass over the rows present when the collector opened.
pub struct PriceRecovery {
    after: i64,
    through: i64,
    pub legacy: BTreeSet<Provider>,
}

impl PriceRecovery {
    pub fn pending(&self) -> bool {
        self.after < self.through
    }
}

pub struct Store {
    conn: Connection,
}

/// Applies each step the database has not seen yet, each in its own
/// transaction, tracked by `PRAGMA user_version`.
fn migrate(conn: &mut Connection, migrations: &[&str]) -> Result<()> {
    let version = conn.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? as usize;
    if version > migrations.len() {
        bail!(
            "database schema version {version} is newer than this app understands ({})",
            migrations.len()
        );
    }
    for (i, sql) in migrations.iter().enumerate().skip(version) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
        tx.commit()?;
    }
    Ok(())
}

/// Store raw counters per branch, but charge a shared shutdown UUID only once.
/// A late insert can change only its own delta and its immediate successor's.
/// This runs inside the transaction that commits the transcript cursor.
fn apply_copilot(tx: &rusqlite::Transaction<'_>, e: &UsageEvent) -> Result<()> {
    let id = &e.session_id;
    let u = e.usage;
    if tx.execute(
        "INSERT INTO copilot_snapshots (session_id, event_id, ts, input, output, cache_read)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT DO NOTHING",
        params![
            id,
            e.event_id,
            e.ts_ms,
            u.input as i64,
            u.output as i64,
            u.cache_read as i64
        ],
    )? == 0
    {
        return Ok(());
    }

    let key = params![id, e.ts_ms, e.event_id];
    let counters = |row: &rusqlite::Row<'_>| -> rusqlite::Result<[i64; 3]> {
        Ok([row.get(0)?, row.get(1)?, row.get(2)?])
    };
    let mut previous = tx
        .query_row(
            "SELECT input, output, cache_read FROM copilot_snapshots
             WHERE session_id = ?1 AND (ts, event_id) < (?2, ?3)
             ORDER BY ts DESC, event_id DESC LIMIT 1",
            key,
            counters,
        )
        .optional()?
        .unwrap_or_default();
    let mut stmt = tx.prepare(
        "SELECT input, output, cache_read, ts, event_id FROM copilot_snapshots
         WHERE session_id = ?1 AND (ts, event_id) >= (?2, ?3)
         ORDER BY ts, event_id LIMIT 2",
    )?;
    let mut rows = stmt.query(key)?;
    while let Some(row) = rows.next()? {
        let current = counters(row)?;
        let ts: i64 = row.get(3)?;
        let event: String = row.get(4)?;
        // A regression marks a fresh segment. Without one, only the increase
        // is safe to count: session.start cannot identify a resume's writer.
        let delta = if current.iter().zip(previous).any(|(a, b)| *a < b) {
            current
        } else {
            std::array::from_fn(|i| current[i] - previous[i])
        };
        previous = current;
        tx.execute(
            "INSERT INTO usage_events (provider, event_id, session_id, model, ts,
                input, output, cache_write_5m, cache_write_1h, cache_read, cost_usd)
             VALUES (?1, ?2, ?3, '', ?4, ?5, ?6, 0, 0, ?7, NULL)
             ON CONFLICT (provider, event_id) DO UPDATE SET input = excluded.input,
                output = excluded.output, cache_read = excluded.cache_read
             WHERE usage_events.session_id = excluded.session_id",
            params![
                Provider::Copilot.as_str(),
                event,
                id,
                ts,
                delta[0],
                delta[1],
                delta[2]
            ],
        )?;
    }
    Ok(())
}

/// Another connection holds the writer lock or invalidated our WAL snapshot.
pub fn is_busy(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<rusqlite::Error>()
        .and_then(rusqlite::Error::sqlite_error_code)
        == Some(rusqlite::ErrorCode::DatabaseBusy)
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .with_context(|| format!("creating {}", dir.display()))?;
        }
        let mut conn =
            Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get::<_, String>(0))?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        migrate(&mut conn, MIGRATIONS)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self> {
        let mut conn = Connection::open_in_memory()?;
        migrate(&mut conn, MIGRATIONS)?;
        Ok(Self { conn })
    }

    pub fn tracked_processes(&self) -> Result<Vec<TrackedProcess>> {
        let mut stmt = self.conn.prepare(
            "SELECT pid, start_time_s, root_pid, root_start_s, provider, session_id, name,
                    ended_at_ms, warned_at_ms, term_sent_at_ms, kept
             FROM tracked_processes ORDER BY pid, start_time_s",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                ProcessIdentity {
                    pid: r.get::<_, i64>(0)? as u32,
                    start_time_s: r.get::<_, i64>(1)? as u64,
                },
                ProcessIdentity {
                    pid: r.get::<_, i64>(2)? as u32,
                    start_time_s: r.get::<_, i64>(3)? as u64,
                },
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, Option<i64>>(7)?,
                r.get::<_, Option<i64>>(8)?,
                r.get::<_, Option<i64>>(9)?,
                r.get::<_, i64>(10)? != 0,
            ))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (
                process,
                root,
                provider,
                session_id,
                name,
                ended_at_ms,
                warned_at_ms,
                term_sent_at_ms,
                kept,
            ) = row?;
            let Some(provider) = Provider::parse(&provider) else {
                eprintln!(
                    "agentpulse: skipping tracked process {} with unknown provider {provider:?}",
                    process.pid
                );
                continue;
            };
            out.push(TrackedProcess {
                process,
                root,
                provider,
                session_id,
                name,
                ended_at_ms,
                warned_at_ms,
                term_sent_at_ms,
                kept,
            });
        }
        Ok(out)
    }

    pub fn save_tracked(&mut self, rows: &[TrackedProcess]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for t in rows {
            tx.execute(
                "INSERT INTO tracked_processes (pid, start_time_s, root_pid, root_start_s,
                    provider, session_id, name, ended_at_ms, warned_at_ms, term_sent_at_ms, kept)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                 ON CONFLICT (pid, start_time_s) DO UPDATE SET
                    root_pid = excluded.root_pid, root_start_s = excluded.root_start_s,
                    provider = excluded.provider, session_id = excluded.session_id,
                    name = excluded.name, ended_at_ms = excluded.ended_at_ms,
                    warned_at_ms = excluded.warned_at_ms,
                    term_sent_at_ms = excluded.term_sent_at_ms, kept = excluded.kept",
                params![
                    t.process.pid as i64,
                    t.process.start_time_s as i64,
                    t.root.pid as i64,
                    t.root.start_time_s as i64,
                    t.provider.as_str(),
                    t.session_id,
                    t.name,
                    t.ended_at_ms,
                    t.warned_at_ms,
                    t.term_sent_at_ms,
                    t.kept as i64,
                ],
            )?;
        }
        Ok(tx.commit()?)
    }

    pub fn delete_tracked(&mut self, ids: &[ProcessIdentity]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for id in ids {
            tx.execute(
                "DELETE FROM tracked_processes WHERE pid = ?1 AND start_time_s = ?2",
                params![id.pid as i64, id.start_time_s as i64],
            )?;
        }
        Ok(tx.commit()?)
    }

    /// Records one clean-up and keeps only the newest hundred.
    pub fn log_cleanup(&mut self, e: &CleanupLogEntry) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO cleanup_log (at_ms, name, provider, session_id, rss_bytes, automatic)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                e.at_ms,
                e.name,
                e.provider.map(Provider::as_str),
                e.session_id,
                e.rss_bytes as i64,
                e.automatic as i64
            ],
        )?;
        tx.execute(
            "DELETE FROM cleanup_log WHERE id NOT IN
               (SELECT id FROM cleanup_log ORDER BY at_ms DESC, id DESC LIMIT ?1)",
            params![CLEANUP_LOG_KEEP],
        )?;
        Ok(tx.commit()?)
    }

    /// Newest first.
    pub fn cleanup_log(&self, limit: usize) -> Result<Vec<CleanupLogEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT at_ms, name, provider, session_id, rss_bytes, automatic
             FROM cleanup_log ORDER BY at_ms DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(CleanupLogEntry {
                at_ms: r.get(0)?,
                name: r.get(1)?,
                provider: r
                    .get::<_, Option<String>>(2)?
                    .as_deref()
                    .and_then(Provider::parse),
                session_id: r.get(3)?,
                rss_bytes: r.get::<_, i64>(4)? as u64,
                automatic: r.get::<_, i64>(5)? != 0,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn offsets(&self) -> Result<HashMap<String, FileCursor>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path, offset, birth, ino FROM ingest_files")?;
        let rows = stmt.query_map([], |r| {
            let path: String = r.get(0)?;
            let birth = r.get::<_, Option<i64>>(2)?.map(|b| b as u64);
            let identity = r
                .get::<_, Option<i64>>(3)?
                .map(|ino| agentpulse_core::FileIdentity {
                    birth,
                    ino: ino as u64,
                });
            Ok((
                path.clone(),
                FileCursor {
                    path,
                    offset: r.get::<_, i64>(1)? as u64,
                    identity,
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Inspect a bounded page of tracked paths. Replay starts at zero
    /// without changing the live reader's offsets or following replacements.
    pub fn price_offsets(
        &self,
        after: &mut i64,
        offsets: &HashMap<String, FileCursor>,
    ) -> Result<HashMap<String, FileCursor>> {
        let mut stmt = self.conn.prepare(
            "SELECT rowid, path, prices_checked FROM ingest_files
             WHERE rowid > ?1 ORDER BY rowid LIMIT 128",
        )?;
        let mut rows = stmt.query([*after])?;
        let mut page = HashMap::new();
        let mut next = *after;
        while let Some(row) = rows.next()? {
            next = row.get(0)?;
            let path: String = row.get(1)?;
            if row.get::<_, Option<bool>>(2)?.is_none()
                && (path.ends_with(".jsonl") || path.ends_with(".jsonl.zst"))
                && let Some(cursor) = offsets.get(&path)
            {
                let mut cursor = cursor.clone();
                cursor.offset = 0;
                page.insert(path, cursor);
            }
        }
        *after = next;
        Ok(page)
    }

    pub fn price_recovery(&self) -> Result<PriceRecovery> {
        Ok(PriceRecovery {
            after: 0,
            through: self.conn.query_row(
                "SELECT COALESCE(MAX(rowid), 0) FROM usage_events",
                [],
                |r| r.get(0),
            )?,
            legacy: BTreeSet::new(),
        })
    }

    /// Inspect at most one page per collector tick, even when every cost is
    /// already known. A restart can safely begin at rowid zero again.
    pub fn recover_prices(
        &mut self,
        pass: &mut PriceRecovery,
        price: &dyn Fn(&UsageEvent) -> Option<f64>,
    ) -> Result<bool> {
        const PAGE: i64 = 1024;
        let tx = self.conn.transaction()?;
        let mut updates = Vec::new();
        let mut next = pass.after;
        {
            let mut stmt = tx.prepare(
                "SELECT rowid, cost_usd, provider, price_flags, model, input - cache_write_30m, output,
                        cache_write_5m, cache_write_1h, cache_read, event_id, session_id, ts, cache_write_30m
                 FROM usage_events WHERE rowid > ?1 AND rowid <= ?2 ORDER BY rowid LIMIT ?3",
            )?;
            let mut rows = stmt.query(params![pass.after, pass.through, PAGE])?;
            while let Some(r) = rows.next()? {
                let id = r.get::<_, i64>(0)?;
                next = id;
                if r.get::<_, Option<f64>>(1)?.is_some() {
                    continue;
                }
                let Some(provider) = Provider::parse(&r.get::<_, String>(2)?) else {
                    continue;
                };
                if provider.history_only() {
                    continue;
                }
                // Older Claude and Codex events need their original tier.
                let flags = match r.get::<_, Option<u8>>(3)? {
                    Some(f) => f,
                    None if matches!(provider, Provider::ClaudeCode | Provider::Codex) => {
                        pass.legacy.insert(provider);
                        continue;
                    }
                    None => 0,
                };
                let e = UsageEvent {
                    event_id: r.get(10)?,
                    session_id: r.get(11)?,
                    ts_ms: r.get(12)?,
                    model: r.get(4)?,
                    usage: TokenUsage {
                        input: r.get::<_, i64>(5)? as u64,
                        output: r.get::<_, i64>(6)? as u64,
                        cache_write_5m: r.get::<_, i64>(7)? as u64,
                        cache_write_30m: r.get::<_, i64>(13)? as u64,
                        cache_write_1h: r.get::<_, i64>(8)? as u64,
                        cache_read: r.get::<_, i64>(9)? as u64,
                    },
                    fast: flags & 1 != 0,
                    us_inference: flags & 2 != 0,
                    unknown_tier: flags & 4 != 0,
                    recorded_usd: None,
                };
                if let Some(usd) = price(&e) {
                    updates.push((id, usd));
                }
            }
        }
        if !updates.is_empty() {
            let mut stmt = tx.prepare(
                "UPDATE usage_events SET cost_usd = ?2 WHERE rowid = ?1 AND cost_usd IS NULL",
            )?;
            for &(id, usd) in &updates {
                stmt.execute(params![id, usd])?;
            }
        }
        tx.commit()?;
        pass.after = if next == pass.after {
            pass.through
        } else {
            next
        };
        Ok(!updates.is_empty())
    }

    /// Replay cannot add events or affect normal offsets, session activity,
    /// recorded charges or rates. Checkpoint files with their recovered prices.
    pub fn recover_tiers(
        &mut self,
        batch: &PollBatch,
        price: &dyn Fn(&UsageEvent) -> Option<f64>,
    ) -> Result<bool> {
        let tx = self.conn.transaction()?;
        let mut changed = false;
        {
            let mut stmt = tx.prepare(
                "UPDATE usage_events SET price_flags = ?1, cost_usd = ?2, cache_write_30m = ?13
                 WHERE provider = ?3 AND event_id = ?4 AND session_id = ?5 AND model = ?6
                   AND ts = ?7 AND input = ?8 AND output = ?9 AND cache_write_5m = ?10
                   AND cache_write_1h = ?11 AND cache_read = ?12
                   AND cost_usd IS NULL AND price_flags IS NULL",
            )?;
            for e in &batch.events {
                let u = e.usage;
                let usd = price(e);
                let n = stmt.execute(params![
                    price_flags(e),
                    usd,
                    batch.provider.as_str(),
                    e.event_id,
                    e.session_id,
                    e.model,
                    e.ts_ms,
                    (u.input + u.cache_write_30m) as i64,
                    u.output as i64,
                    u.cache_write_5m as i64,
                    u.cache_write_1h as i64,
                    u.cache_read as i64,
                    u.cache_write_30m as i64
                ])?;
                changed |= n > 0 && (usd.is_some() || u.cache_write_30m > 0);
            }
        }
        for f in batch.files.iter().filter(|f| f.offset > 0) {
            tx.execute(
                "UPDATE ingest_files SET prices_checked = 1 WHERE path = ?1 AND offset <= ?2",
                params![f.path, f.offset as i64],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Applies a whole poll in one transaction, so offsets never run ahead of
    /// the data they cover. Replaying a batch changes nothing.
    pub fn apply(
        &mut self,
        batch: &PollBatch,
        price: &dyn Fn(&UsageEvent) -> Option<f64>,
    ) -> Result<()> {
        let provider = batch.provider.as_str();
        let tx = self.conn.transaction()?;

        for e in &batch.events {
            let u = &e.usage;
            if batch.provider == Provider::Copilot {
                apply_copilot(&tx, e)?;
                continue;
            }
            // A re-read of the same response may carry fuller usage (streaming
            // writes it more than once): keep the larger one. session_id stays.
            tx.execute(
                "INSERT INTO usage_events (provider, event_id, session_id, model, ts,
                    input, output, cache_write_5m, cache_write_1h, cache_read, cost_usd, price_flags, cache_write_30m)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
                 ON CONFLICT (provider, event_id) DO UPDATE SET
                    model = excluded.model, ts = excluded.ts,
                    input = excluded.input, output = excluded.output,
                    cache_write_5m = excluded.cache_write_5m,
                    cache_write_1h = excluded.cache_write_1h,
                    cache_read = excluded.cache_read, cache_write_30m = excluded.cache_write_30m,
                    cost_usd = COALESCE(excluded.cost_usd, usage_events.cost_usd),
                    price_flags = excluded.price_flags
                 WHERE excluded.input + excluded.output + excluded.cache_write_5m
                       + excluded.cache_write_1h + excluded.cache_read
                     > usage_events.input + usage_events.output + usage_events.cache_write_5m
                       + usage_events.cache_write_1h + usage_events.cache_read",
                params![
                    provider,
                    e.event_id,
                    e.session_id,
                    e.model,
                    e.ts_ms,
                    (u.input + u.cache_write_30m) as i64,
                    u.output as i64,
                    u.cache_write_5m as i64,
                    u.cache_write_1h as i64,
                    u.cache_read as i64,
                    price(e),
                    price_flags(e),
                    u.cache_write_30m as i64,
                ],
            )?;
        }

        for d in &batch.sessions {
            // A fork containing only copied history has no independent exit yet.
            if batch.provider == Provider::Copilot && !tx.query_row(
                "SELECT EXISTS (SELECT 1 FROM usage_events WHERE provider = ?1 AND session_id = ?2)",
                params![provider, d.session_id], |row| row.get::<_, bool>(0),
            )? {
                continue;
            }
            let stored = tx
                .query_row(
                    "SELECT project_path, model, started_at, last_activity_at, active_ms, last_error
                     FROM sessions WHERE provider = ?1 AND session_id = ?2",
                    params![provider, d.session_id],
                    |r| {
                        Ok((
                            r.get::<_, Option<String>>(0)?,
                            r.get::<_, Option<String>>(1)?,
                            r.get::<_, Option<i64>>(2)?,
                            r.get::<_, Option<i64>>(3)?,
                            r.get::<_, i64>(4)?,
                            r.get::<_, bool>(5)?,
                        ))
                    },
                )
                .optional()?
                .unwrap_or((None, None, None, None, 0, false));
            let (path, model, started, last, active, error) = stored;
            // History carries no execution time. A replayed shutdown
            // cannot override a newer exit.
            let (last, active, error) = if batch.provider.history_only() {
                let end = d.timestamps_ms.last().copied();
                let failed = if end > last {
                    d.last_error.unwrap_or(error)
                } else {
                    error
                };
                (last.max(end), 0, failed)
            } else {
                let (last, active) =
                    fold_active(last, active as u64, &d.timestamps_ms, ACTIVE_GAP_MS);
                (last, active, d.last_error.unwrap_or(error))
            };
            let started = [started, d.timestamps_ms.iter().copied().min()]
                .into_iter()
                .flatten()
                .min();
            // An upsert, not a replace, so the recorded cost columns survive.
            tx.execute(
                "INSERT INTO sessions (provider, session_id, project_path, model,
                    started_at, last_activity_at, active_ms, last_error)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (provider, session_id) DO UPDATE SET
                    project_path = excluded.project_path, model = excluded.model,
                    started_at = excluded.started_at,
                    last_activity_at = excluded.last_activity_at,
                    active_ms = excluded.active_ms, last_error = excluded.last_error",
                params![
                    provider,
                    d.session_id,
                    path.or_else(|| d.project_path.clone()),
                    d.model.clone().or(model),
                    started,
                    last,
                    active as i64,
                    error,
                ],
            )?;
            // Records are cumulative: the one current at the later time wins.
            if let Some(c) = &d.recorded_cost {
                tx.execute(
                    "UPDATE sessions SET recorded_cost_usd = ?3, recorded_cost_as_of = ?4,
                        recorded_cost_unknown_models = ?5
                     WHERE provider = ?1 AND session_id = ?2
                       AND (recorded_cost_as_of IS NULL OR recorded_cost_as_of < ?4)",
                    params![provider, d.session_id, c.usd, c.as_of_ms, c.unknown_models],
                )?;
            }
        }

        for f in &batch.files {
            tx.execute(
                "INSERT INTO ingest_files (path, offset, birth, ino, prices_checked) VALUES (?1, ?2, ?3, ?4, 1)
                 ON CONFLICT (path) DO UPDATE SET offset = excluded.offset,
                    birth = excluded.birth, ino = excluded.ino",
                params![
                    f.path,
                    f.offset as i64,
                    f.identity.and_then(|i| i.birth.map(|b| b as i64)),
                    f.identity.map(|i| i.ino as i64)
                ],
            )?;
        }

        tx.commit()?;
        Ok(())
    }

    /// Sessions of `provider` active at or after `since_ms`, newest first.
    /// Totals cover all of each session's events, not only those after `since_ms`.
    pub fn sessions_since(&self, provider: Provider, since_ms: i64) -> Result<Vec<SessionRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT s.session_id, s.project_path, s.model, s.started_at, s.last_activity_at,
                    s.active_ms, s.last_error,
                    COALESCE(SUM(e.input - e.cache_write_30m), 0), COALESCE(SUM(e.output), 0),
                    COALESCE(SUM(e.cache_write_5m), 0), COALESCE(SUM(e.cache_write_1h), 0),
                    COALESCE(SUM(e.cache_read), 0),
                    COALESCE(SUM(e.cost_usd), 0.0), COUNT(e.cost_usd),
                    COUNT(e.event_id) - COUNT(e.cost_usd),
                    s.recorded_cost_usd, s.recorded_cost_as_of, s.recorded_cost_unknown_models,
                    COALESCE(SUM(e.cache_write_30m), 0)
             FROM sessions s
             LEFT JOIN usage_events e
               ON e.provider = s.provider AND e.session_id = s.session_id
             WHERE s.provider = ?1 AND s.last_activity_at >= ?2
             GROUP BY s.session_id
             ORDER BY s.last_activity_at DESC",
        )?;
        let rows = stmt.query_map(params![provider.as_str(), since_ms], |r| {
            Ok(SessionRow {
                session_id: r.get(0)?,
                project_path: r.get(1)?,
                model: r.get(2)?,
                started_at_ms: r.get(3)?,
                last_activity_at_ms: r.get(4)?,
                active_ms: r.get::<_, i64>(5)? as u64,
                last_error: r.get(6)?,
                tokens: TokenUsage {
                    input: r.get::<_, i64>(7)? as u64,
                    output: r.get::<_, i64>(8)? as u64,
                    cache_write_5m: r.get::<_, i64>(9)? as u64,
                    cache_write_30m: r.get::<_, i64>(18)? as u64,
                    cache_write_1h: r.get::<_, i64>(10)? as u64,
                    cache_read: r.get::<_, i64>(11)? as u64,
                },
                cost_usd: r.get(12)?,
                priced_events: r.get::<_, i64>(13)? as u64,
                unpriced_events: r.get::<_, i64>(14)? as u64,
                recorded_cost: match (r.get(15)?, r.get(16)?) {
                    (Some(usd), Some(as_of_ms)) => Some(RecordedCost {
                        usd,
                        as_of_ms,
                        unknown_models: r.get::<_, Option<bool>>(17)?.unwrap_or(false),
                    }),
                    _ => None,
                },
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Usage of `provider` per local day for events in `[from_ms, to_ms)`,
    /// oldest first. Days without events are absent.
    pub fn daily_usage(
        &self,
        provider: Provider,
        from_ms: i64,
        to_ms: i64,
    ) -> Result<Vec<DayUsage>> {
        let mut stmt = self.conn.prepare(DAILY_USAGE_SQL)?;
        let rows = stmt.query_map(params![provider.as_str(), from_ms, to_ms], |r| {
            Ok(DayUsage {
                day: r.get(0)?,
                cost_usd: r.get(1)?,
                priced_events: r.get::<_, i64>(2)? as u64,
                unpriced_events: r.get::<_, i64>(3)? as u64,
                input: r.get::<_, i64>(4)? as u64,
                cache_write: r.get::<_, i64>(5)? as u64,
                cache_read: r.get::<_, i64>(6)? as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Both ranked dimensions for the same half-open range as daily Usage.
    pub fn usage_breakdown(
        &self,
        provider: Provider,
        from_ms: i64,
        to_ms: i64,
    ) -> Result<UsageBreakdown> {
        let mut stmt = self.conn.prepare(USAGE_BREAKDOWN_SQL)?;
        let mut result = UsageBreakdown::default();
        let mut rows = stmt.query(params![provider.as_str(), from_ms, to_ms])?;
        while let Some(r) = rows.next()? {
            let group = UsageGroup {
                key: r.get(1)?,
                tokens: r.get::<_, i64>(2)? as u64,
                cost_usd: r.get(3)?,
                unpriced_events: r.get::<_, i64>(4)? as u64,
            };
            if r.get::<_, i64>(0)? == 0 {
                result.models.push(group);
            } else {
                result.projects.push(group);
            }
        }
        Ok(result)
    }

    /// Time of `provider`'s oldest stored event.
    pub fn first_event_ms(&self, provider: Provider) -> Result<Option<i64>> {
        Ok(self
            .conn
            .query_row(FIRST_EVENT_SQL, params![provider.as_str()], |r| r.get(0))?)
    }

    /// Cache tokens per provider and model for events in `[from_ms, to_ms)`
    /// that read or wrote the cache. Sums cover priced events only, as the
    /// cost figures do. Rows of a provider this version does not know are left out.
    pub fn cache_reads_by_model(&self, from_ms: i64, to_ms: i64) -> Result<Vec<ModelCacheReads>> {
        let mut stmt = self.conn.prepare(
            "SELECT provider, model,
                    COALESCE(SUM(cache_read) FILTER (WHERE cost_usd IS NOT NULL), 0),
                    COALESCE(SUM(cache_write_5m) FILTER (WHERE cost_usd IS NOT NULL), 0),
                    COALESCE(SUM(cache_write_1h) FILTER (WHERE cost_usd IS NOT NULL), 0),
                    COUNT(cost_usd), COUNT(*) - COUNT(cost_usd),
                    COALESCE(SUM(cache_write_30m) FILTER (WHERE cost_usd IS NOT NULL), 0)
             FROM usage_events
             WHERE ts >= ?1 AND ts < ?2
               AND cache_read + cache_write_5m + cache_write_1h + cache_write_30m > 0
             GROUP BY provider, model ORDER BY provider, model",
        )?;
        let rows = stmt.query_map(params![from_ms, to_ms], |r| {
            let row = |provider| {
                Ok(ModelCacheReads {
                    provider,
                    model: r.get(1)?,
                    cache_read: r.get::<_, i64>(2)? as u64,
                    cache_write_5m: r.get::<_, i64>(3)? as u64,
                    cache_write_1h: r.get::<_, i64>(4)? as u64,
                    cache_write_30m: r.get::<_, i64>(7)? as u64,
                    events: r.get::<_, i64>(5)? as u64,
                    unpriced_events: r.get::<_, i64>(6)? as u64,
                })
            };
            // A newer build's agent is left out on purpose, as from sessions and Usage days.
            Provider::parse(&r.get::<_, String>(0)?)
                .map(row)
                .transpose()
        })?;
        let rows: Vec<Option<ModelCacheReads>> = rows.collect::<rusqlite::Result<_>>()?;
        Ok(rows.into_iter().flatten().collect())
    }

    /// `provider`'s sessions with events at or after `since_ms`, each with its
    /// runs of activity since then, ordered by first event.
    pub fn lanes_since(&self, provider: Provider, since_ms: i64) -> Result<Vec<Lane>> {
        if provider.history_only() {
            return Ok(vec![]); // No activity timeline.
        }
        let mut stmt = self.conn.prepare(LANES_SQL)?;
        let mut lanes: Vec<Lane> = Vec::new();
        let mut rows = stmt.query(params![provider.as_str(), since_ms])?;
        while let Some(r) = rows.next()? {
            let (id, path, ts): (String, Option<String>, i64) = (r.get(0)?, r.get(1)?, r.get(2)?);
            match lanes.last_mut() {
                Some(l) if l.session_id == id => extend_runs(&mut l.runs, ts, ACTIVE_GAP_MS),
                _ => lanes.push(Lane {
                    session_id: id,
                    project_path: path,
                    runs: vec![(ts, ts)],
                }),
            }
        }
        lanes.sort_by_key(|l| l.runs[0].0);
        Ok(lanes)
    }

    /// Every usage event of one session, oldest first.
    pub fn session_requests(&self, provider: Provider, session_id: &str) -> Result<Vec<Request>> {
        if provider.history_only() {
            return Ok(vec![]); // No request timeline.
        }
        let mut stmt = self.conn.prepare(
            "SELECT ts, model, input + cache_write_5m + cache_write_1h + cache_read, cost_usd
             FROM usage_events WHERE provider = ?1 AND session_id = ?2
             ORDER BY ts, event_id",
        )?;
        let rows = stmt.query_map(params![provider.as_str(), session_id], |r| {
            Ok(Request {
                ts_ms: r.get(0)?,
                model: r.get(1)?,
                prompt_tokens: r.get::<_, i64>(2)? as u64,
                cost_usd: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Each provider's totals over events at or after `since_ms`. A provider
    /// without such events, or one this version does not know, is absent.
    pub fn totals_by_provider(&self, since_ms: i64) -> Result<BTreeMap<Provider, Totals>> {
        // Grouping across all providers scans the entire provider/time index.
        // Seek to the cutoff for each known provider in one read snapshot.
        let tx = self.conn.unchecked_transaction()?;
        let mut stmt = tx.prepare(TOTALS_SQL)?;
        let mut totals = BTreeMap::new();
        for p in Provider::ALL {
            let row = stmt
                .query_row(params![p.as_str(), since_ms], |r| {
                    Ok(Totals {
                        tokens: TokenUsage {
                            input: r.get::<_, i64>(0)? as u64,
                            output: r.get::<_, i64>(1)? as u64,
                            cache_write_5m: r.get::<_, i64>(2)? as u64,
                            cache_write_1h: r.get::<_, i64>(3)? as u64,
                            cache_read: r.get::<_, i64>(4)? as u64,
                            cache_write_30m: r.get::<_, i64>(9)? as u64,
                        },
                        cost_usd: r.get(5)?,
                        priced_events: r.get::<_, i64>(6)? as u64,
                        unpriced_events: r.get::<_, i64>(7)? as u64,
                        sessions: r.get::<_, i64>(8)? as u64,
                    })
                })
                .optional()?;
            if let Some(row) = row {
                totals.insert(p, row);
            }
        }
        drop(stmt);
        tx.commit()?;
        Ok(totals)
    }
}

/// Adds an event at `ts` (not before the last one) to the runs: it joins the
/// last run when at most `gap_ms` after it, else starts a new one. The same
/// rule as active time ([`fold_active`]).
fn extend_runs(runs: &mut Vec<(i64, i64)>, ts: i64, gap_ms: i64) {
    match runs.last_mut() {
        Some(last) if ts - last.1 <= gap_ms => last.1 = last.1.max(ts),
        _ => runs.push((ts, ts)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentpulse_core::{FileCursor, SessionDelta};

    const P: Provider = Provider::ClaudeCode;

    #[test]
    fn tracked_processes_survive_reopening() {
        let dir = std::env::temp_dir().join(format!("ap-tracked-{}", std::process::id()));
        let path = dir.join("t.db");
        let row = TrackedProcess {
            process: ProcessIdentity {
                pid: 42,
                start_time_s: 7,
            },
            root: ProcessIdentity {
                pid: 40,
                start_time_s: 5,
            },
            provider: Provider::Codex,
            session_id: "s".into(),
            name: "node".into(),
            ended_at_ms: Some(9),
            warned_at_ms: None,
            term_sent_at_ms: None,
            kept: true,
        };
        Store::open(&path)
            .unwrap()
            .save_tracked(std::slice::from_ref(&row))
            .unwrap();
        assert_eq!(
            Store::open(&path).unwrap().tracked_processes().unwrap(),
            vec![row.clone()]
        );
        let mut s = Store::open(&path).unwrap();
        s.delete_tracked(&[row.process]).unwrap();
        assert!(s.tracked_processes().unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cleanup_log_keeps_the_newest_hundred() {
        let mut s = Store::open_in_memory().unwrap();
        for i in 0..105 {
            s.log_cleanup(&CleanupLogEntry {
                at_ms: i,
                name: "python3".into(),
                provider: None,
                session_id: None,
                rss_bytes: 1,
                automatic: true,
            })
            .unwrap();
        }
        let log = s.cleanup_log(1000).unwrap();
        assert_eq!(log.len(), 100);
        assert_eq!((log[0].at_ms, log[99].at_ms), (104, 5));
    }

    fn seed_legacy(old: &Store) {
        old.conn.execute_batch(
            "INSERT INTO sessions (provider, session_id, started_at, last_activity_at) VALUES ('claude-code', 's', 1, 1);
             INSERT INTO usage_events VALUES ('claude-code', 'e', 's', 'm', 1, 3, 4, 0, 0, 0, 1.0);",
        ).unwrap();
    }

    #[test]
    fn legacy_tiers_require_a_matching_record_and_checkpoint_atomically() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn, &MIGRATIONS[..6]).unwrap();
        let mut s = Store { conn };
        seed_legacy(&s);
        s.conn.execute_batch(
            "INSERT INTO ingest_files (path, offset) VALUES ('/a.jsonl', 42);
             INSERT INTO usage_events SELECT provider, 'missing', session_id, model, ts, input, output, 0, 0, 0, NULL FROM usage_events;
             INSERT INTO usage_events SELECT provider, 'zero', session_id, model, ts, input, output, 0, 0, 0, 0.0 FROM usage_events WHERE event_id = 'e';",
        ).unwrap();
        migrate(&mut s.conn, MIGRATIONS).unwrap();
        let offsets = s.offsets().unwrap();
        let mut pass = s.price_recovery().unwrap();
        assert!(!s.recover_prices(&mut pass, &flat).unwrap());
        assert!(pass.legacy.contains(&P));
        let mut b = batch(
            ["e", "zero", "missing", "absent"]
                .map(|id| ev(id, "s", 1, tokens(3, 4)))
                .into(),
            vec![],
        );
        b.events[2].usage.output += 1;
        b.files[0].offset = 21;
        assert!(!s.recover_tiers(&b, &flat).unwrap());
        assert_eq!(s.price_offsets(&mut 0, &offsets).unwrap().len(), 1);
        b.events[2].usage.output -= 1;
        b.events[2].fast = true;
        b.files[0].offset = 42;
        // A later price table can recover the tier even after the file disappears.
        assert!(!s.recover_tiers(&b, &|_| None).unwrap());
        assert!(s.price_offsets(&mut 0, &offsets).unwrap().is_empty());
        let mut pass = s.price_recovery().unwrap();
        assert!(
            s.recover_prices(&mut pass, &|e| e.fast.then_some(2.))
                .unwrap()
        );
        assert!(!s.recover_tiers(&b, &flat).unwrap());
        assert_eq!(s.offsets().unwrap(), offsets);
        let t = all(&s, 0);
        assert_eq!((t.cost_usd, t.priced_events, t.unpriced_events), (3., 3, 0));
        assert_eq!(t.tokens, tokens(9, 12));
    }

    #[test]
    fn codex_writes_survive_legacy_replay_and_later_pricing_without_double_counting() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn, &MIGRATIONS[..6]).unwrap();
        conn.execute_batch(
            "INSERT INTO usage_events VALUES ('codex', 'old', 's', 'm', 1, 40, 2, 0, 0, 60, NULL);",
        )
        .unwrap();
        migrate(&mut conn, MIGRATIONS).unwrap();
        let mut s = Store { conn };
        let usage = TokenUsage {
            input: 30,
            cache_write_30m: 10,
            cache_read: 60,
            output: 2,
            ..Default::default()
        };
        let mut b = batch(vec![ev("old", "s", 1, usage)], vec![delta("s", &[1])]);
        b.provider = Provider::Codex;
        assert!(s.recover_tiers(&b, &|_| None).unwrap());
        b.events[0].event_id = "new".into();
        s.apply(&b, &|_| None).unwrap();
        let mut pass = s.price_recovery().unwrap();
        assert!(
            s.recover_prices(&mut pass, &|e| {
                assert_eq!(e.usage, usage);
                Some(1.)
            })
            .unwrap()
        );
        assert!(!s.recover_tiers(&b, &|_| Some(9.)).unwrap());
        let t = all(&s, 0);
        assert_eq!((t.tokens.total(), t.cost_usd), (204, 2.));
        assert_eq!(
            s.sessions_since(Provider::Codex, 0).unwrap()[0].tokens,
            t.tokens
        );
        let day = &s.daily_usage(Provider::Codex, 0, 10).unwrap()[0];
        assert_eq!((day.input, day.cache_read, day.cache_write), (60, 120, 20));
        assert_eq!(
            s.cache_reads_by_model(0, 10).unwrap()[0].cache_write_30m,
            20
        );
    }

    #[test]
    fn price_pages_restart_without_recharging_or_chasing_new_rows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let mut s = Store::open(&path).unwrap();
        let mut events: Vec<_> = (0..1026)
            .map(|i| ev(&i.to_string(), "s", 1, tokens(1, 1)))
            .collect();
        events[0].unknown_tier = true;
        events[1025].us_inference = true;
        s.apply(&batch(events, vec![]), &|_| None).unwrap();
        let mut pass = s.price_recovery().unwrap();
        assert!(
            s.recover_prices(&mut pass, &|e| (!e.unknown_tier).then_some(1.))
                .unwrap()
        );
        assert!(pass.pending());
        assert_eq!(all(&s, 0).priced_events, 1023);
        drop(s);
        let mut s = Store::open(&path).unwrap();
        let mut pass = s.price_recovery().unwrap();
        s.apply(
            &batch(vec![ev("new", "s", 1, tokens(1, 1))], vec![]),
            &|_| None,
        )
        .unwrap();
        while pass.pending() {
            s.recover_prices(&mut pass, &|e| {
                (!e.unknown_tier).then_some(if e.us_inference { 3. } else { 2. })
            })
            .unwrap();
        }
        let t = all(&s, 0);
        assert_eq!(
            (t.cost_usd, t.priced_events, t.unpriced_events),
            (1028., 1025, 2)
        );
    }

    #[test]
    fn migration_four_keeps_existing_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn, &MIGRATIONS[..3]).unwrap();
        let mut old = Store { conn };
        seed_legacy(&old);
        old.conn
            .execute(
                "INSERT INTO ingest_files (path, offset) VALUES ('/a.jsonl', 42)",
                [],
            )
            .unwrap();
        migrate(&mut old.conn, MIGRATIONS).unwrap();
        assert_eq!(old.sessions_since(P, 0).unwrap().len(), 1);
        assert!(old.tracked_processes().unwrap().is_empty());
    }

    fn tokens(input: u64, output: u64) -> TokenUsage {
        TokenUsage {
            input,
            output,
            ..Default::default()
        }
    }

    fn ev(id: &str, session: &str, ts: i64, usage: TokenUsage) -> UsageEvent {
        UsageEvent {
            event_id: id.into(),
            session_id: session.into(),
            model: "m".into(),
            ts_ms: ts,
            usage,
            fast: false,
            us_inference: false,
            unknown_tier: false,
            recorded_usd: None,
        }
    }

    fn delta(session: &str, ts: &[i64]) -> SessionDelta {
        SessionDelta {
            session_id: session.into(),
            timestamps_ms: ts.to_vec(),
            ..Default::default()
        }
    }

    fn batch(events: Vec<UsageEvent>, sessions: Vec<SessionDelta>) -> PollBatch {
        PollBatch {
            provider: P,
            files: vec![FileCursor {
                path: "/a.jsonl".into(),
                offset: 42,
                identity: None,
            }],
            events,
            sessions,
            more: false,
            rate_limits: None,
        }
    }

    fn flat(_: &UsageEvent) -> Option<f64> {
        Some(1.0)
    }

    /// Every provider's totals added up.
    fn all(s: &Store, since_ms: i64) -> Totals {
        let mut t = Totals::default();
        for p in s.totals_by_provider(since_ms).unwrap().values() {
            t += p;
        }
        t
    }

    #[test]
    fn copilot_baseline_and_charge_roll_back_if_cursor_cannot_commit() {
        let mut store = Store::open_in_memory().unwrap();
        let mut b = batch(
            vec![ev("shutdown", "s", 1, tokens(100, 20))],
            vec![delta("s", &[1])],
        );
        b.provider = Provider::Copilot;
        store
            .conn
            .execute_batch(
                "CREATE TRIGGER reject_cursor BEFORE INSERT ON ingest_files
             BEGIN SELECT RAISE(ABORT, 'synthetic failure'); END;",
            )
            .unwrap();
        assert!(store.apply(&b, &flat).is_err());
        assert!(store.offsets().unwrap().is_empty());
        assert_eq!(all(&store, 0).tokens.total(), 0);
        assert!(
            store
                .sessions_since(Provider::Copilot, 0)
                .unwrap()
                .is_empty()
        );
        store
            .conn
            .execute_batch("DROP TRIGGER reject_cursor")
            .unwrap();
        store.apply(&b, &flat).unwrap();
        assert_eq!(all(&store, 0).tokens.total(), 120);
        assert_eq!(store.offsets().unwrap()["/a.jsonl"].offset, 42);
    }

    #[test]
    fn applying_a_batch_twice_equals_once() {
        let b = batch(
            vec![
                ev("e1", "s", 100, tokens(10, 5)),
                ev("e2", "s", 200, tokens(1, 1)),
            ],
            vec![delta("s", &[100, 200])],
        );
        let mut once = Store::open_in_memory().unwrap();
        once.apply(&b, &flat).unwrap();
        let mut twice = Store::open_in_memory().unwrap();
        twice.apply(&b, &flat).unwrap();
        twice.apply(&b, &flat).unwrap();
        assert_eq!(
            once.sessions_since(P, 0).unwrap(),
            twice.sessions_since(P, 0).unwrap()
        );
        assert_eq!(all(&once, 0), all(&twice, 0));
        assert_eq!(once.offsets().unwrap(), twice.offsets().unwrap());
        assert_eq!(all(&twice, 0).tokens, tokens(11, 6));
    }

    #[test]
    fn fuller_response_with_no_price_keeps_previous_charge() {
        for usd in [0., 0.01] {
            let mut s = Store::open_in_memory().unwrap();
            let mut b = batch(vec![ev("e", "s", 1, tokens(10, 1))], vec![]);
            s.apply(&b, &|_| Some(usd)).unwrap();
            b.events[0].usage.output += 5;
            b.events[0].unknown_tier = true;
            s.apply(&b, &|_| None).unwrap();
            let row = &s.session_requests(P, "s").unwrap()[0];
            assert_eq!(row.cost_usd, Some(usd));
            assert_eq!(all(&s, 0).tokens.output, 6);
        }
    }

    #[test]
    fn larger_usage_wins_in_either_order() {
        let small = batch(vec![ev("e", "s", 100, tokens(1, 1))], vec![]);
        let mut big_ev = ev("e", "s", 150, tokens(10, 20));
        big_ev.model = "m2".into();
        let big = batch(vec![big_ev], vec![]);
        for order in [[&small, &big], [&big, &small]] {
            let mut s = Store::open_in_memory().unwrap();
            for b in order {
                s.apply(b, &flat).unwrap();
            }
            let t = all(&s, 0);
            assert_eq!(t.tokens, tokens(10, 20));
            assert_eq!(t.priced_events, 1);
            let model: String = s
                .conn
                .query_row("SELECT model FROM usage_events", [], |r| r.get(0))
                .unwrap();
            assert_eq!(model, "m2");
        }
    }

    #[test]
    fn event_seen_in_two_sessions_stays_with_the_first() {
        let mut s = Store::open_in_memory().unwrap();
        s.apply(
            &batch(
                vec![ev("e", "a", 100, tokens(5, 5))],
                vec![delta("a", &[100]), delta("b", &[100])],
            ),
            &flat,
        )
        .unwrap();
        s.apply(
            &batch(vec![ev("e", "b", 100, tokens(50, 50))], vec![]),
            &flat,
        )
        .unwrap();
        let rows = s.sessions_since(P, 0).unwrap();
        let a = rows.iter().find(|r| r.session_id == "a").unwrap();
        let b = rows.iter().find(|r| r.session_id == "b").unwrap();
        assert_eq!(a.tokens, tokens(50, 50));
        assert_eq!(b.tokens, TokenUsage::default());
        assert_eq!(all(&s, 0).tokens, tokens(50, 50));
        assert_eq!(all(&s, 0).sessions, 1);
    }

    #[test]
    fn active_time_folds_across_batches() {
        let mut s = Store::open_in_memory().unwrap();
        s.apply(
            &batch(
                vec![],
                vec![delta("s", &[0, 10_000, 30_000, 330_000, 335_000])],
            ),
            &flat,
        )
        .unwrap();
        let r = &s.sessions_since(P, 0).unwrap()[0];
        assert_eq!(
            (r.active_ms, r.started_at_ms, r.last_activity_at_ms),
            (35_000, Some(0), Some(335_000))
        );
        s.apply(&batch(vec![], vec![delta("s", &[340_000])]), &flat)
            .unwrap();
        let r = &s.sessions_since(P, 0).unwrap()[0];
        assert_eq!(
            (r.active_ms, r.started_at_ms, r.last_activity_at_ms),
            (40_000, Some(0), Some(340_000))
        );
    }

    #[test]
    fn session_fields_update_only_when_present() {
        let mut s = Store::open_in_memory().unwrap();
        let mut d = delta("s", &[10]);
        d.project_path = Some("/p1".into());
        d.model = Some("m1".into());
        d.last_error = Some(true);
        s.apply(&batch(vec![], vec![d]), &flat).unwrap();
        let mut d = delta("s", &[20]);
        d.project_path = Some("/p2".into());
        d.model = Some("m2".into());
        s.apply(&batch(vec![], vec![d]), &flat).unwrap();
        let r = &s.sessions_since(P, 0).unwrap()[0];
        assert_eq!(r.project_path.as_deref(), Some("/p1"));
        assert_eq!(r.model.as_deref(), Some("m2"));
        assert!(r.last_error);
        let mut d = delta("s", &[30]);
        d.last_error = Some(false);
        s.apply(&batch(vec![], vec![d]), &flat).unwrap();
        assert!(!s.sessions_since(P, 0).unwrap()[0].last_error);
        // An earlier first timestamp lowers started_at.
        s.apply(&batch(vec![], vec![delta("s", &[5])]), &flat)
            .unwrap();
        assert_eq!(s.sessions_since(P, 0).unwrap()[0].started_at_ms, Some(5));
    }

    #[test]
    fn unpriced_events_are_counted_and_cost_nothing() {
        let mut s = Store::open_in_memory().unwrap();
        let price = |e: &UsageEvent| (e.event_id != "u").then_some(2.5);
        s.apply(
            &batch(
                vec![
                    ev("p1", "s", 1, tokens(1, 0)),
                    ev("p2", "s", 2, tokens(1, 0)),
                    ev("u", "s", 3, tokens(1, 0)),
                ],
                vec![delta("s", &[1, 2, 3])],
            ),
            &price,
        )
        .unwrap();
        let r = &s.sessions_since(P, 0).unwrap()[0];
        assert_eq!(
            (r.cost_usd, r.priced_events, r.unpriced_events),
            (5.0, 2, 1)
        );
        let t = all(&s, 0);
        assert_eq!(
            (t.cost_usd, t.priced_events, t.unpriced_events),
            (5.0, 2, 1)
        );
        s.apply(
            &batch(vec![ev("none", "s2", 4, tokens(1, 0))], vec![]),
            &|_| None,
        )
        .unwrap();
        assert_eq!(all(&s, 0).unpriced_events, 2);
    }

    #[test]
    fn totals_boundary_is_inclusive() {
        let mut s = Store::open_in_memory().unwrap();
        s.apply(
            &batch(
                vec![
                    ev("a", "s", 99, tokens(1, 0)),
                    ev("b", "s", 100, tokens(2, 0)),
                ],
                vec![],
            ),
            &flat,
        )
        .unwrap();
        assert_eq!(all(&s, 100).tokens, tokens(2, 0));
        assert_eq!(all(&s, 101).tokens, TokenUsage::default());
        assert_eq!(all(&s, 101).sessions, 0);
    }

    #[test]
    fn totals_and_cache_use_are_split_by_provider() {
        let mut s = Store::open_in_memory().unwrap();
        s.apply(
            &batch(
                vec![
                    ev("a", "s1", 100, full(1, 0, 0, 10)),
                    ev("b", "s2", 100, full(2, 0, 0, 0)),
                ],
                vec![],
            ),
            &flat,
        )
        .unwrap();
        let mut codex = batch(vec![ev("a", "s1", 100, full(4, 5, 0, 20))], vec![]);
        codex.provider = Provider::Codex;
        codex.files[0].path = "/codex.jsonl".into();
        s.apply(&codex, &|_| None).unwrap();
        // A newer build's agent: left out, never an error.
        s.conn
            .execute(
                "INSERT INTO usage_events VALUES ('future', 'x', 's', 'm', 100, 1, 1, 1, 1, 1, 1.0, NULL, 0)",
                [],
            )
            .unwrap();
        assert!(s.totals_by_provider(101).unwrap().is_empty());
        let t = s.totals_by_provider(100).unwrap();
        assert_eq!(t.keys().copied().collect::<Vec<_>>(), [P, Provider::Codex]);
        let claude = &t[&P];
        assert_eq!(
            (claude.tokens.input, claude.cost_usd, claude.sessions),
            (3, 2.0, 2)
        );
        let codex = &t[&Provider::Codex];
        assert_eq!(
            (
                codex.tokens.cache_read,
                codex.unpriced_events,
                codex.sessions
            ),
            (20, 1, 1)
        );
        let r = s.cache_reads_by_model(0, 200).unwrap();
        let got: Vec<_> = r
            .iter()
            .map(|m| (m.provider, m.cache_read, m.events, m.unpriced_events))
            .collect();
        assert_eq!(got, [(P, 10, 1, 0), (Provider::Codex, 0, 0, 1)]);
    }

    #[test]
    fn sessions_since_keeps_empty_sessions_and_filters_provider() {
        let mut s = Store::open_in_memory().unwrap();
        s.apply(&batch(vec![], vec![delta("empty", &[500])]), &flat)
            .unwrap();
        let mut other = batch(vec![], vec![delta("codex-s", &[600])]);
        other.provider = Provider::Codex;
        s.apply(&other, &flat).unwrap();
        s.apply(&batch(vec![], vec![delta("old", &[10])]), &flat)
            .unwrap();
        let rows = s.sessions_since(P, 100).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].session_id, "empty");
        assert_eq!(rows[0].tokens, TokenUsage::default());
        assert_eq!(
            (
                rows[0].cost_usd,
                rows[0].priced_events,
                rows[0].unpriced_events
            ),
            (0.0, 0, 0)
        );
        assert_eq!(
            s.sessions_since(Provider::Codex, 100).unwrap()[0].session_id,
            "codex-s"
        );
    }

    #[test]
    fn same_ids_under_two_providers_never_collide() {
        let mut s = Store::open_in_memory().unwrap();
        let mut d = delta("same", &[100]);
        d.model = Some("claude-m".into());
        s.apply(
            &batch(vec![ev("same-event", "same", 100, tokens(1, 2))], vec![d]),
            &flat,
        )
        .unwrap();
        let mut d = delta("same", &[200]);
        d.model = Some("codex-m".into());
        let mut codex = batch(vec![ev("same-event", "same", 200, tokens(10, 20))], vec![d]);
        codex.provider = Provider::Codex;
        codex.files[0].path = "/codex/rollout.jsonl".into();
        s.apply(&codex, &flat).unwrap();
        let claude = &s.sessions_since(P, 0).unwrap()[0];
        let codex = &s.sessions_since(Provider::Codex, 0).unwrap()[0];
        assert_eq!(
            (claude.tokens, claude.model.as_deref()),
            (tokens(1, 2), Some("claude-m"))
        );
        assert_eq!(
            (codex.tokens, codex.model.as_deref()),
            (tokens(10, 20), Some("codex-m"))
        );
        let t = all(&s, 0);
        assert_eq!((t.tokens, t.sessions), (tokens(11, 22), 2));
    }

    #[test]
    fn sessions_are_ordered_newest_first() {
        let mut s = Store::open_in_memory().unwrap();
        s.apply(
            &batch(
                vec![],
                vec![delta("a", &[100]), delta("b", &[300]), delta("c", &[200])],
            ),
            &flat,
        )
        .unwrap();
        let ids: Vec<_> = s
            .sessions_since(P, 0)
            .unwrap()
            .into_iter()
            .map(|r| r.session_id)
            .collect();
        assert_eq!(ids, ["b", "c", "a"]);
    }

    #[test]
    fn identity_migration_preserves_existing_offsets() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("usage.db");
        let mut conn = Connection::open(&path).unwrap();
        migrate(&mut conn, &MIGRATIONS[..4]).unwrap();
        conn.execute(
            "INSERT INTO ingest_files (path, offset) VALUES ('/legacy', 123)",
            [],
        )
        .unwrap();
        drop(conn);
        let mut store = Store::open(&path).unwrap();
        let cursor = store.offsets().unwrap().remove("/legacy").unwrap();
        assert_eq!(cursor.offset, 123);
        assert_eq!(cursor.identity, None);
        let mut b = batch(vec![], vec![]);
        b.files = vec![FileCursor {
            identity: Some(agentpulse_core::FileIdentity {
                birth: Some(7),
                ino: u64::MAX,
            }),
            ..cursor
        }];
        store.apply(&b, &flat).unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.offsets().unwrap()["/legacy"], b.files[0]);
        let mut store = store;
        b.files[0].identity.as_mut().unwrap().birth = None;
        store.apply(&b, &flat).unwrap();
        assert_eq!(store.offsets().unwrap()["/legacy"], b.files[0]);
    }

    #[test]
    fn offsets_round_trip() {
        let mut s = Store::open_in_memory().unwrap();
        let mut b = batch(vec![], vec![]);
        b.files = vec![
            FileCursor {
                path: "/a".into(),
                offset: 1,
                identity: None,
            },
            FileCursor {
                path: "/b".into(),
                offset: 2,
                identity: None,
            },
        ];
        s.apply(&b, &flat).unwrap();
        b.files = vec![FileCursor {
            path: "/a".into(),
            offset: 9,
            identity: None,
        }];
        s.apply(&b, &flat).unwrap();
        let o = s.offsets().unwrap();
        assert_eq!(
            o,
            HashMap::from([
                ("/a".to_string(), b.files[0].clone()),
                (
                    "/b".to_string(),
                    FileCursor {
                        path: "/b".into(),
                        offset: 2,
                        identity: None
                    }
                )
            ])
        );
    }

    #[test]
    fn concurrent_sessions_keep_their_own_totals() {
        let mut s = Store::open_in_memory().unwrap();
        s.apply(
            &batch(
                vec![
                    ev("1", "a", 1, tokens(1, 0)),
                    ev("2", "b", 2, tokens(2, 0)),
                    ev("3", "c", 3, tokens(3, 0)),
                    ev("4", "c", 4, tokens(4, 0)),
                ],
                vec![delta("a", &[1]), delta("b", &[2]), delta("c", &[3, 4])],
            ),
            &flat,
        )
        .unwrap();
        let rows = s.sessions_since(P, 0).unwrap();
        assert_eq!(rows.len(), 3);
        let by = |id: &str| {
            rows.iter()
                .find(|r| r.session_id == id)
                .unwrap()
                .tokens
                .input
        };
        assert_eq!((by("a"), by("b"), by("c")), (1, 2, 7));
        assert_eq!(all(&s, 0).sessions, 3);
    }

    #[test]
    fn migrations_upgrade_stepwise_and_refuse_newer_databases() {
        let step1 = "CREATE TABLE t (a INTEGER);";
        let step2 = "ALTER TABLE t ADD COLUMN b INTEGER NOT NULL DEFAULT 7;";
        let version = |c: &Connection| {
            c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap()
        };

        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn, &[step1]).unwrap();
        conn.execute("INSERT INTO t (a) VALUES (1)", []).unwrap();
        assert_eq!(version(&conn), 1);

        migrate(&mut conn, &[step1, step2]).unwrap();
        assert_eq!(version(&conn), 2);
        let row: (i64, i64) = conn
            .query_row("SELECT a, b FROM t", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!(row, (1, 7));

        migrate(&mut conn, &[step1, step2]).unwrap();
        assert_eq!(version(&conn), 2);
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM t", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );

        assert!(migrate(&mut conn, &[step1]).is_err());
    }

    fn cost(usd: f64, as_of_ms: i64, unknown_models: bool) -> RecordedCost {
        RecordedCost {
            usd,
            as_of_ms,
            unknown_models,
        }
    }

    fn costed(session: &str, ts: &[i64], c: RecordedCost) -> SessionDelta {
        SessionDelta {
            recorded_cost: Some(c),
            ..delta(session, ts)
        }
    }

    #[test]
    fn recorded_cost_keeps_the_latest_in_either_order_and_survives_updates() {
        let early = batch(vec![], vec![costed("s", &[10], cost(1.5, 1_000, true))]);
        let late = batch(vec![], vec![costed("s", &[20], cost(2.25, 2_000, false))]);
        for order in [[&early, &late], [&late, &early]] {
            let mut s = Store::open_in_memory().unwrap();
            for b in order {
                s.apply(b, &flat).unwrap();
                s.apply(b, &flat).unwrap();
            }
            let r = &s.sessions_since(P, 0).unwrap()[0];
            assert_eq!(r.recorded_cost, Some(cost(2.25, 2_000, false)));
            // Later activity without a cost record leaves it in place.
            s.apply(&batch(vec![], vec![delta("s", &[30])]), &flat)
                .unwrap();
            let r = &s.sessions_since(P, 0).unwrap()[0];
            assert_eq!(r.recorded_cost, Some(cost(2.25, 2_000, false)));
            assert_eq!(r.last_activity_at_ms, Some(30));
        }
        let mut s = Store::open_in_memory().unwrap();
        s.apply(&batch(vec![], vec![delta("none", &[1])]), &flat)
            .unwrap();
        assert_eq!(s.sessions_since(P, 0).unwrap()[0].recorded_cost, None);
    }

    #[test]
    fn recorded_cost_migration_keeps_data_and_rereads_files() {
        let mut conn = Connection::open_in_memory().unwrap();
        migrate(&mut conn, &MIGRATIONS[..1]).unwrap();
        let mut old = Store { conn };
        seed_legacy(&old);
        old.conn
            .execute(
                "INSERT INTO ingest_files (path, offset) VALUES ('/a.jsonl', 42)",
                [],
            )
            .unwrap();
        assert_eq!(
            old.conn
                .query_row("SELECT offset FROM ingest_files", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            42
        );

        migrate(&mut old.conn, MIGRATIONS).unwrap();
        assert_eq!(
            old.conn
                .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            MIGRATIONS.len() as i64
        );
        assert!(old.offsets().unwrap().is_empty(), "transcripts are re-read");
        let r = &old.sessions_since(P, 0).unwrap()[0];
        assert_eq!((r.tokens, r.recorded_cost), (tokens(3, 4), None));
        // The re-read converges on the same rows, now with the cost record.
        old.apply(
            &batch(
                vec![ev("e", "s", 1, tokens(3, 4))],
                vec![costed("s", &[1], cost(0.5, 9, false))],
            ),
            &flat,
        )
        .unwrap();
        let r = &old.sessions_since(P, 0).unwrap()[0];
        assert_eq!(r.tokens, tokens(3, 4));
        assert_eq!(r.active_ms, 0);
        assert_eq!(r.recorded_cost, Some(cost(0.5, 9, false)));
        assert_eq!(all(&old, 0).priced_events, 1);
    }

    /// Local wall-clock time as Unix ms, for day-boundary tests that hold in any time zone.
    fn local(y: i32, m: u32, d: u32, h: u32, min: u32) -> i64 {
        use chrono::TimeZone;
        chrono::Local
            .with_ymd_and_hms(y, m, d, h, min, 0)
            .earliest()
            .unwrap()
            .timestamp_millis()
    }

    fn full(input: u64, cw5: u64, cw1: u64, cr: u64) -> TokenUsage {
        TokenUsage {
            input,
            output: 7,
            cache_write_5m: cw5,
            cache_write_30m: 0,
            cache_write_1h: cw1,
            cache_read: cr,
        }
    }

    #[test]
    fn breakdown_reconciles_and_splits_event_models_without_merging_projects() {
        let mut s = Store::open_in_memory().unwrap();
        let mut switched = ev("b", "s", 11, full(10, 2, 3, 4));
        switched.model = "other".into();
        let mut a = delta("s", &[10, 11]);
        a.project_path = Some("/one/app".into());
        let mut b = delta("t", &[12]);
        b.project_path = Some("/two/app".into());
        s.apply(
            &batch(
                vec![
                    ev("a", "s", 10, full(1, 2, 3, 4)),
                    switched,
                    ev("c", "t", 12, tokens(3, 4)),
                    ev("u", "missing", 13, tokens(5, 6)),
                    ev("excluded", "s", 9, tokens(100, 100)),
                ],
                vec![a, b],
            ),
            &|e| (e.event_id != "u").then_some(1.5),
        )
        .unwrap();
        let result = s.usage_breakdown(P, 10, i64::MAX).unwrap();
        let totals = &s.totals_by_provider(10).unwrap()[&P];
        for rows in [&result.models, &result.projects] {
            assert_eq!(
                rows.iter().map(|r| r.tokens).sum::<u64>(),
                totals.tokens.total()
            );
            assert_eq!(
                rows.iter().map(|r| r.cost_usd).sum::<f64>(),
                totals.cost_usd
            );
            assert_eq!(rows.iter().map(|r| r.unpriced_events).sum::<u64>(), 1);
        }
        assert_eq!(result.models.len(), 2);
        assert_eq!(result.projects.len(), 3);
        let project = result
            .projects
            .iter()
            .find(|r| r.key.as_deref() == Some("/one/app"))
            .unwrap();
        assert_eq!(
            project.tokens,
            full(1, 2, 3, 4).total() + full(10, 2, 3, 4).total()
        );
        assert_eq!(
            result
                .projects
                .iter()
                .find(|r| r.key.is_none())
                .unwrap()
                .unpriced_events,
            1
        );
        assert!(
            s.usage_breakdown(Provider::Codex, 10, i64::MAX)
                .unwrap()
                .models
                .is_empty()
        );
        assert_eq!(
            s.usage_breakdown(P, 11, 12).unwrap().models[0]
                .key
                .as_deref(),
            Some("other")
        );
    }

    #[test]
    fn daily_usage_groups_by_local_day_and_keeps_unpriced_apart() {
        let mut s = Store::open_in_memory().unwrap();
        let late = local(2026, 11, 10, 23, 30);
        let early = local(2026, 11, 11, 0, 30);
        let price = |e: &UsageEvent| (e.event_id != "u").then_some(1.5);
        s.apply(
            &batch(
                vec![
                    ev("a", "s", late, full(1, 2, 3, 4)),
                    ev("b", "s", early, full(10, 0, 0, 40)),
                    ev("u", "s", early + 1, full(100, 0, 0, 0)),
                    ev("later", "s", local(2026, 11, 12, 12, 0), tokens(1, 0)),
                ],
                vec![],
            ),
            &price,
        )
        .unwrap();
        let mut codex = batch(vec![ev("c", "s", early, tokens(5, 0))], vec![]);
        codex.provider = Provider::Codex;
        s.apply(&codex, &price).unwrap();

        let days = s.daily_usage(P, late, local(2026, 11, 12, 0, 0)).unwrap();
        assert_eq!(
            days,
            [
                DayUsage {
                    day: "2026-11-10".into(),
                    cost_usd: 1.5,
                    priced_events: 1,
                    unpriced_events: 0,
                    input: 1,
                    cache_write: 5,
                    cache_read: 4,
                },
                DayUsage {
                    day: "2026-11-11".into(),
                    cost_usd: 1.5,
                    priced_events: 1,
                    unpriced_events: 1,
                    input: 110,
                    cache_write: 0,
                    cache_read: 40,
                },
            ]
        );
        // The range is half-open and per provider.
        assert_eq!(
            s.daily_usage(P, late + 1, early + 1).unwrap()[0].priced_events,
            1
        );
        assert_eq!(
            s.daily_usage(Provider::Codex, 0, i64::MAX).unwrap().len(),
            1
        );
        assert!(
            s.daily_usage(Provider::OpenCode, 0, i64::MAX)
                .unwrap()
                .is_empty()
        );
        assert_eq!(s.first_event_ms(P).unwrap(), Some(late));
        assert_eq!(s.first_event_ms(Provider::OpenCode).unwrap(), None);
    }

    #[test]
    fn cache_use_is_summed_per_model_in_range_over_priced_events() {
        let mut s = Store::open_in_memory().unwrap();
        let mut b = ev("b", "s", 20, full(0, 0, 0, 200));
        b.model = "other".into();
        let price = |e: &UsageEvent| (e.event_id != "u").then_some(1.0);
        s.apply(
            &batch(
                vec![
                    ev("a", "s", 10, full(0, 7, 0, 100)),
                    b,
                    ev("none", "s", 20, full(5, 0, 0, 0)),
                    ev("w", "s", 25, full(0, 0, 9, 0)),
                    ev("c", "s", 30, full(0, 0, 0, 300)),
                    ev("u", "s", 30, full(0, 50, 50, 500)),
                    ev("out", "s", 40, full(0, 0, 0, 999)),
                ],
                vec![],
            ),
            &price,
        )
        .unwrap();
        let r = s.cache_reads_by_model(10, 40).unwrap();
        let got: Vec<_> = r
            .iter()
            .map(|m| {
                (
                    m.model.as_str(),
                    m.cache_read,
                    m.cache_write_5m,
                    m.cache_write_1h,
                    m.events,
                    m.unpriced_events,
                )
            })
            .collect();
        assert_eq!(got, [("m", 400, 7, 9, 3, 1), ("other", 200, 0, 0, 1, 0)]);
    }

    #[test]
    fn per_provider_range_queries_use_the_provider_ts_index() {
        let s = Store::open_in_memory().unwrap();
        for sql in [
            DAILY_USAGE_SQL,
            TOTALS_SQL,
            FIRST_EVENT_SQL,
            LANES_SQL,
            USAGE_BREAKDOWN_SQL,
        ] {
            let mut stmt = s
                .conn
                .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
                .unwrap();
            let args = ["claude-code", "0", "1"];
            let n = stmt.parameter_count();
            let plan: Vec<String> = stmt
                .query_map(rusqlite::params_from_iter(&args[..n]), |r| r.get(3))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            assert!(
                plan.iter().any(
                    |step| step.contains("INDEX usage_events_provider_ts (provider=?")
                        && (sql != TOTALS_SQL || step.contains("ts>?"))
                ),
                "{sql}\n{plan:#?}"
            );
        }
    }

    #[test]
    fn runs_split_on_gaps_longer_than_active_time_allows() {
        let mut runs = vec![];
        for ts in [
            0,
            ACTIVE_GAP_MS,
            ACTIVE_GAP_MS + 1,
            3 * ACTIVE_GAP_MS + 2,
            3 * ACTIVE_GAP_MS + 2,
        ] {
            extend_runs(&mut runs, ts, ACTIVE_GAP_MS);
        }
        assert_eq!(
            runs,
            [
                (0, ACTIVE_GAP_MS + 1),
                (3 * ACTIVE_GAP_MS + 2, 3 * ACTIVE_GAP_MS + 2)
            ]
        );
    }

    #[test]
    fn lanes_cover_sessions_with_events_since_and_order_by_first_event() {
        let mut s = Store::open_in_memory().unwrap();
        let mut d = delta("b", &[0]);
        d.project_path = Some("/p/b".into());
        s.apply(
            &batch(
                vec![
                    ev("old", "a", 50, tokens(1, 0)),
                    ev("a1", "a", 1_000, tokens(1, 0)),
                    ev("a2", "a", 30_000, tokens(1, 0)),
                    ev("a3", "a", 500_000, tokens(1, 0)),
                    ev("b1", "b", 900, tokens(1, 0)),
                ],
                vec![d],
            ),
            &flat,
        )
        .unwrap();
        let lanes = s.lanes_since(P, 100).unwrap();
        assert_eq!(
            lanes,
            [
                Lane {
                    session_id: "b".into(),
                    project_path: Some("/p/b".into()),
                    runs: vec![(900, 900)],
                },
                Lane {
                    session_id: "a".into(),
                    project_path: None,
                    runs: vec![(1_000, 30_000), (500_000, 500_000)],
                },
            ]
        );
        assert!(s.lanes_since(Provider::Codex, 0).unwrap().is_empty());
    }

    #[test]
    fn session_requests_list_context_size_and_cost_in_order() {
        let mut s = Store::open_in_memory().unwrap();
        let price = |e: &UsageEvent| (e.event_id != "u").then_some(0.25);
        s.apply(
            &batch(
                vec![
                    ev("2", "s", 200, full(1, 2, 3, 4)),
                    ev("u", "s", 300, full(5, 0, 0, 0)),
                    ev("1", "s", 100, tokens(9, 9)),
                    ev("x", "other", 150, tokens(1, 1)),
                ],
                vec![],
            ),
            &price,
        )
        .unwrap();
        let r = s.session_requests(P, "s").unwrap();
        let got: Vec<_> = r
            .iter()
            .map(|q| (q.ts_ms, q.prompt_tokens, q.cost_usd))
            .collect();
        assert_eq!(
            got,
            [(100, 9, Some(0.25)), (200, 10, Some(0.25)), (300, 5, None)]
        );
        assert_eq!(r[0].model, "m");
        assert!(s.session_requests(Provider::Codex, "s").unwrap().is_empty());
    }

    #[test]
    fn open_creates_private_file_and_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("data");
        let file = dir.join("agentpulse.db");
        let mut s = Store::open(&file).unwrap();
        s.apply(
            &batch(vec![ev("e", "s", 1, tokens(1, 1))], vec![delta("s", &[1])]),
            &flat,
        )
        .unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&file), 0o600);
        assert_eq!(mode(&dir), 0o700);
        drop(s);
        // Reopening an existing database works and keeps the data.
        assert_eq!(all(&Store::open(&file).unwrap(), 0).tokens, tokens(1, 1));
    }
}
