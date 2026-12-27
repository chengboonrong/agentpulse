//! GitHub Copilot CLI. Only durable shutdown summaries establish a finished
//! session. Per-call assistant.usage is ephemeral and checkpoints overlap.
//! No message, tool, command, path, model name or error text leaves the parser.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use agentpulse_core::{
    AgentAdapter, FileCursor, FileIdentity, LiveSession, PollBatch, Provider, SessionDelta,
    TokenUsage, UsageEvent,
};
use serde::{Deserialize, de::IgnoredAny};

use crate::tail::{Groups, Tailer, TranscriptFile, identity_of, open_checked, ts_ms};

pub struct CopilotAdapter {
    root: PathBuf,
    tail: Tailer,
    journals: Journals,
    now: fn() -> i64,
}

impl CopilotAdapter {
    pub fn new(root: PathBuf) -> Self {
        let mut tail = Tailer::new();
        tail.strict_paths = true;
        tail.file_budget = PAGE;
        // Reserve at most 1 MiB of the shared budget for predecessor probes.
        tail.read_budget -= PAGE as u64 * HEADER_BYTES;
        Self {
            root,
            tail,
            journals: Journals::default(),
            now: || chrono::Utc::now().timestamp_millis(),
        }
    }

    pub fn default_root() -> Option<PathBuf> {
        root_from(std::env::var_os("COPILOT_HOME"), std::env::var_os("HOME"))
    }

    pub fn detected() -> bool {
        Self::default_root().is_some_and(|root| real_dir(&root))
    }

    pub fn with_rescan_interval(mut self, interval: Duration) -> Self {
        self.tail.rescan_interval = interval;
        self
    }

    pub fn with_read_budget(mut self, bytes: u64) -> Self {
        self.tail.read_budget = bytes.min(self.tail.read_budget);
        self
    }
}

fn root_from(config: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    config
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            home.filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".copilot"))
        })
}

fn real_dir(path: &Path) -> bool {
    let mut current = PathBuf::new();
    path.is_absolute()
        && path.components().all(|part| {
            current.push(part);
            fs::symlink_metadata(&current).is_ok_and(|m| m.is_dir())
        })
}

// Skip custom names. The directory name becomes both a session ID and a cursor component.
fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Link<'a> {
    #[serde(rename = "type")]
    kind: &'a str,
    id: &'a str,
    timestamp: &'a str,
    #[serde(borrow, deserialize_with = "Option::deserialize")]
    parent_id: Option<&'a str>,
    #[serde(default)]
    ephemeral: bool,
    #[serde(default)]
    checkpoint: bool,
    #[serde(borrow)]
    data: Predecessor<'a>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Predecessor<'a> {
    version: u32,
    session_id: &'a str,
    previous_file: &'a str,
}

fn predecessor(line: &[u8], sid: &str) -> Option<u64> {
    let link: Link = serde_json::from_slice(line).ok()?;
    if link.kind != "session.journal_link"
        || !uuid(link.id)
        || ts_ms(link.timestamp).is_none()
        || link.parent_id.is_some_and(|id| !uuid(id))
        || link.ephemeral
        || link.checkpoint
        || link.data.version != 1
        || link.data.session_id != sid
    {
        return None;
    }
    let digits = link
        .data
        .previous_file
        .strip_prefix("events.")?
        .strip_suffix(".jsonl")?;
    if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

// The first physical line is needed even on restart at EOF. Keep only the
// parsed number. A cache miss costs at most 8 KiB of the discovery allowance.
const HEADER_BYTES: u64 = 8192;
const PAGE: usize = 128;
const CACHE_LIMIT: usize = 4096;

struct Header {
    identity: FileIdentity,
    size: u64,
    modified: SystemTime,
    previous: Option<u64>,
}

#[derive(Default)]
struct Journals {
    headers: HashMap<PathBuf, Header>,
    next: Option<Position>,
    caught_up: bool,
}

// Archive numbers are never reused. A rename, deletion or new rotation
// invalidates the continuation, so restart that session at its current head.
struct Position {
    sid: String,
    number: Option<u64>,
    directory: (FileIdentity, SystemTime),
}

// On case-insensitive volumes a different spelling may resolve to a
// regular file. Never open the resolved path itself.
fn journal_metadata(path: &Path) -> Option<fs::Metadata> {
    let meta = fs::symlink_metadata(path).ok()?;
    (meta.is_file() && path.canonicalize().ok()?.file_name() == path.file_name()).then_some(meta)
}

impl Journals {
    fn cached(&self, path: &Path, meta: &fs::Metadata) -> Option<&Header> {
        self.headers.get(path).filter(|h| {
            h.identity == identity_of(meta)
                && h.size == meta.len()
                && Some(h.modified) == meta.modified().ok()
        })
    }

    fn probe(&mut self, path: &Path, sid: &str, meta: &fs::Metadata) -> Option<u64> {
        let identity = identity_of(meta);
        let size = meta.len();
        let modified = meta.modified().ok()?;
        let (file, opened, _) = open_checked(path, None, true).ok()?;
        if identity_of(&opened) != identity {
            return None;
        }
        let mut line = vec![];
        let mut reader = BufReader::new(file.take(HEADER_BYTES.min(opened.len())));
        reader.read_until(b'\n', &mut line).ok()?;
        let previous = line
            .ends_with(b"\n")
            .then(|| predecessor(&line, sid))
            .flatten();
        if self.headers.len() == CACHE_LIMIT {
            self.headers.clear();
        }
        self.headers.insert(
            path.to_owned(),
            Header {
                identity,
                size,
                modified,
                previous,
            },
        );
        previous
    }

    fn discover(
        &mut self,
        state: &Path,
        offsets: &HashMap<String, FileCursor>,
        since_ms: i64,
        positions: &mut Vec<(PathBuf, Position)>,
    ) -> std::io::Result<Groups> {
        let mut ids = vec![];
        for entry in fs::read_dir(state)?.flatten() {
            let Ok(id) = entry.file_name().into_string() else {
                continue;
            };
            if uuid(&id) && entry.file_type().is_ok_and(|t| t.is_dir()) {
                ids.push(id);
            }
        }
        ids.sort_unstable();
        let start = self.next.take();
        let mut groups = vec![];
        let mut hot_heads = vec![];
        for id in ids {
            let dir = state.join(&id);
            let Ok(meta) = fs::symlink_metadata(&dir) else {
                continue;
            };
            if !meta.is_dir() {
                continue;
            }
            let Ok(modified) = meta.modified() else {
                continue;
            };
            let directory = (identity_of(&meta), modified);
            let mut number = start
                .as_ref()
                .filter(|s| s.sid == id && s.directory == directory)
                .and_then(|s| s.number);
            let skipped = start.as_ref().is_some_and(|s| id < s.sid);
            if number.is_some() || skipped {
                let path = dir.join("events.jsonl");
                if self.headers.contains_key(&path) && journal_metadata(&path).is_some() {
                    hot_heads.push((
                        id.clone(),
                        vec![TranscriptFile {
                            path,
                            is_main: true,
                        }],
                    ));
                }
                if skipped {
                    continue;
                }
            }
            loop {
                let path = match number {
                    None => dir.join("events.jsonl"),
                    Some(n) => dir.join(format!("events.{n}.jsonl")),
                };
                let Some(meta) = journal_metadata(&path) else {
                    break;
                };
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
                let cursor = offsets.get(path.to_string_lossy().as_ref());
                if cursor.is_none() && mtime.map_or(0, |d| d.as_millis() as i64) < since_ms {
                    break;
                }
                // Revalidating an already committed link needs only metadata.
                // Directory churn can force us to retrace the chain from its
                // head. Charge only probes and files with work left to do.
                let cached = self.cached(&path, &meta);
                let settled = cached
                    .zip(cursor)
                    .is_some_and(|(h, c)| c.identity == Some(h.identity) && c.offset == h.size);
                if !settled {
                    let position = Position {
                        sid: id.clone(),
                        number,
                        directory,
                    };
                    if positions.len() == PAGE {
                        self.next = Some(position);
                        return Ok(groups);
                    }
                    positions.push((path.clone(), position));
                }
                let previous = match cached {
                    Some(h) => h.previous,
                    None => self.probe(&path, &id, &meta),
                };
                // Keep already visited heads hot, but behind unfinished work.
                // A growing head must not spend a small byte budget every
                // time an unrelated directory write forces revalidation.
                let head = number.is_none();
                let revisiting = head
                    && start
                        .as_ref()
                        .is_some_and(|s| s.sid == id && s.number.is_some());
                if !settled || head {
                    let target = if settled || revisiting {
                        &mut hot_heads
                    } else {
                        &mut groups
                    };
                    target.push((
                        id.clone(),
                        vec![TranscriptFile {
                            path,
                            is_main: head,
                        }],
                    ));
                }
                // Forks can skip numbers. Never infer adjacency or follow a
                // path provided by an event.
                let Some(n) = previous.filter(|&n| number.is_none_or(|current| n < current)) else {
                    break;
                };
                number = Some(n);
            }
        }
        // The shared tailer checks budgets between groups. Each physical
        // journal has its own group, even within one session.
        groups.extend(hot_heads);
        Ok(groups)
    }
}

// Large tool results can occupy a single line. Drain them in bounded chunks,
// committing the cursor only once a newline arrives.
fn read_records(
    file: &mut fs::File,
    start: u64,
    size: u64,
    mut each: impl FnMut(&[u8]),
) -> std::io::Result<u64> {
    const LIMIT: u64 = 1024 * 1024;
    file.seek(SeekFrom::Start(start))?;
    let mut reader = BufReader::new(file.take(size - start));
    let mut buf = Vec::new();
    let mut offset = start;
    let mut bytes = 0;
    loop {
        buf.clear();
        let n = reader.by_ref().take(LIMIT).read_until(b'\n', &mut buf)?;
        if n == 0 {
            return Ok(offset);
        }
        bytes += n as u64;
        if buf.last() == Some(&b'\n') {
            if bytes <= LIMIT {
                each(&buf);
            }
            offset += bytes;
            bytes = 0;
        }
    }
}

#[derive(Deserialize)]
enum Kind {
    #[serde(rename = "session.shutdown")]
    Shutdown,
}

#[derive(Deserialize)]
struct Record<'a> {
    #[serde(rename = "type")]
    _kind: Kind,
    id: &'a str,
    timestamp: &'a str,
    #[serde(default)]
    ephemeral: bool,
    #[serde(default)]
    checkpoint: bool,
    #[serde(rename = "agentId")]
    agent_id: Option<IgnoredAny>,
    #[serde(borrow)]
    data: Shutdown<'a>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Shutdown<'a> {
    shutdown_type: &'a str,
    session_start_time: i64,
    // Only borrow keys for the duration of this line. Even custom model IDs
    // are discarded, and the summary is never priced as an API request.
    #[serde(borrow)]
    model_metrics: HashMap<&'a str, Metric>,
}

#[derive(Deserialize)]
struct Metric {
    usage: Usage,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Usage {
    input_tokens: u32,
    output_tokens: u32,
    cache_read_tokens: u32,
    cache_write_tokens: u32,
}

fn shutdown(line: &[u8], sid: &str, now: fn() -> i64) -> Option<(UsageEvent, i64, bool)> {
    let r: Record = serde_json::from_slice(line).ok()?;
    if r.ephemeral || r.checkpoint || r.agent_id.is_some() || !uuid(r.id) {
        return None;
    }
    let failed = match r.data.shutdown_type {
        "routine" => false,
        "error" => true,
        _ => return None,
    };
    let start = r.data.session_start_time;
    let end = ts_ms(r.timestamp)?;
    if start <= 0 || start > end || end > now() {
        return None;
    }
    let mut usage = TokenUsage::default();
    for metric in r.data.model_metrics.values() {
        let u = &metric.usage;
        // Cache writes have no TTL here. Leave them in inclusive input.
        let input = u.input_tokens.checked_sub(u.cache_read_tokens)?;
        if u.cache_write_tokens > input {
            return None;
        }
        usage.input += u64::from(input);
        usage.cache_read += u64::from(u.cache_read_tokens);
        usage.output += u64::from(u.output_tokens);
    }
    if usage.total() == 0 {
        return None;
    }
    Some((
        UsageEvent {
            event_id: format!("copilot:{}", r.id.to_ascii_lowercase()),
            session_id: sid.to_owned(),
            model: String::new(),
            ts_ms: end,
            usage,
            fast: false,
            us_inference: false,
            unknown_tier: true,
            recorded_usd: None,
        },
        start,
        failed,
    ))
}

impl AgentAdapter for CopilotAdapter {
    fn provider(&self) -> Provider {
        Provider::Copilot
    }

    fn poll(
        &mut self,
        offsets: &HashMap<String, FileCursor>,
        since_ms: i64,
    ) -> anyhow::Result<PollBatch> {
        let state = self.root.join("session-state");
        let mut batch = PollBatch {
            provider: self.provider(),
            files: vec![],
            sessions: vec![],
            events: vec![],
            more: false,
            rate_limits: None,
        };
        if !real_dir(&state) {
            return Ok(batch);
        }
        let now = self.now;
        let mut positions = vec![];

        (batch.files, batch.more) = self.tail.poll(
            &HashSet::new(),
            offsets,
            since_ms,
            || {
                self.journals
                    .discover(&state, offsets, since_ms, &mut positions)
            },
            |f| {
                f.path
                    .parent()
                    .is_some_and(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()))
            },
            |sid, _, file, start, size| {
                let mut seen = HashSet::new();
                let mut summaries = vec![];
                let end = read_records(file, start, size, |line| {
                    if let Some(summary) = shutdown(line, sid, now)
                        && seen.insert(summary.0.event_id.clone())
                    {
                        summaries.push(summary);
                    }
                })?;
                summaries.sort_by_key(|(e, _, _)| e.ts_ms);
                if let Some((last, _, failed)) = summaries.last() {
                    let first = summaries.iter().map(|(_, t, _)| *t).min().unwrap();
                    batch.sessions.push(SessionDelta {
                        session_id: sid.to_owned(),
                        timestamps_ms: vec![first, last.ts_ms],
                        last_error: Some(*failed),
                        ..Default::default()
                    });
                    batch
                        .events
                        .extend(summaries.into_iter().map(|(event, _, _)| event));
                }
                Ok(end)
            },
        )?;
        // Continue just after the journal that consumed the byte budget,
        // even if more data arrives at the head on every poll.
        if batch.more
            && let Some(last) = batch.files.last()
            && let Some((_, next)) = positions
                .into_iter()
                .skip_while(|(p, _)| p != Path::new(&last.path))
                .nth(1)
        {
            self.journals.next = Some(next);
        }
        // After backfill, an empty page (for example after header eviction)
        // is maintenance. Continue on the next regular tick without making
        // the collector spin or showing the indexing banner.
        let pending = batch.more || self.journals.next.is_some();
        batch.more = pending && (!self.journals.caught_up || !batch.files.is_empty());
        self.journals.caught_up = !batch.more;
        self.tail.finish_linked_scan(pending);
        Ok(batch)
    }

    fn live_sessions(&self) -> anyhow::Result<Vec<LiveSession>> {
        Ok(vec![])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_replaces_the_entire_default_directory() {
        let s = |v: &str| Some(OsString::from(v));
        assert_eq!(root_from(s("/custom"), s("/home")), Some("/custom".into()));
        assert_eq!(root_from(s(""), s("/home")), Some("/home/.copilot".into()));
        assert_eq!(root_from(None, None), None);
    }
    #[test]
    fn later_file_can_finish_after_poll_begins() {
        use std::sync::atomic::{AtomicI64, Ordering};
        static TIME: AtomicI64 = AtomicI64::new(1794906000000);
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        for n in 0..2 {
            let path = root
                .join("session-state")
                .join(format!("{n:08}-1111-4222-8333-444444444444"));
            fs::create_dir_all(&path).unwrap();
            let line = serde_json::json!({
                "type":"session.shutdown","id":format!("{n:08}-1111-4222-8333-444444444444"),
                "timestamp":format!("2026-11-17T09:00:0{n}Z"),
                "data":{"sessionStartTime":1794906000000i64,"shutdownType":"routine",
                    "modelMetrics":{"test":{"usage":{"inputTokens":10,"outputTokens":2,"cacheReadTokens":0,"cacheWriteTokens":0}}}}
            });
            fs::write(path.join("events.jsonl"), format!("{line}\n")).unwrap();
        }
        let mut adapter = CopilotAdapter::new(root);
        adapter.now = || TIME.fetch_add(1000, Ordering::Relaxed);
        let b = adapter.poll(&HashMap::new(), 0).unwrap();
        assert_eq!(b.files.len(), 2);
        assert_eq!(b.events.len(), 2);
    }
}
