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

use crate::tail::{Groups, HOT_WINDOW, Tailer, TranscriptFile, identity_of, open_checked, ts_ms};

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
    archive_number(link.data.previous_file)
}

fn archive_number(name: &str) -> Option<u64> {
    let digits = name.strip_prefix("events.")?.strip_suffix(".jsonl")?;
    if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

// Each page opens at most PAGE journals. Only chains that were followed to
// their end are cached, so memory does not grow with the number of archives.
const HEADER_BYTES: u64 = 8192;
const PAGE: usize = if cfg!(test) { 4 } else { 128 };
const CACHE_LIMIT: usize = if cfg!(test) { 8 } else { 4096 };

#[derive(Clone, Copy, PartialEq)]
struct Stamp {
    identity: FileIdentity,
    size: u64,
    modified: SystemTime,
}

impl Stamp {
    fn new(meta: &fs::Metadata) -> Option<Self> {
        Some(Self {
            identity: identity_of(meta),
            size: meta.len(),
            modified: meta.modified().ok()?,
        })
    }

    fn committed(&self, cursor: Option<&FileCursor>) -> bool {
        cursor.is_some_and(|c| c.identity == Some(self.identity) && c.offset == self.size)
    }

    /// Same file, possibly with more appended.
    fn grew_from(&self, old: &Stamp) -> bool {
        self.identity == old.identity && self.size >= old.size
    }
}

/// Creating, renaming or deleting a journal changes the directory's stamp.
#[derive(Clone, Copy)]
struct Chain {
    directory: Stamp,
    head: Stamp,
}

#[derive(Default)]
struct Journals {
    /// Fully read chains by session. Entries beyond the limit are not
    /// admitted. Their sessions are only probed again, a page per rescan.
    completed: HashMap<String, Chain>,
    next: Option<Position>,
    caught_up: bool,
}

/// Where the next page continues.
struct Position {
    sid: String,
    chain: Chain,
    number: Option<u64>,
    /// Archives between the head and `number`, as descending (high, low) runs.
    links: Vec<(u64, u64)>,
    /// All of those were read to their end.
    settled: bool,
}

struct Visit {
    path: PathBuf,
    stamp: Stamp,
    position: Position,
    /// The chain ends here.
    end: bool,
}

// On case-insensitive volumes a different spelling may resolve to a
// regular file. Never open the resolved path itself. A file already read to
// its end under this path passed that costlier check before. A file without a
// cursor must be recent enough, which is cheaper to rule out first.
fn journal(path: &Path, cursor: Option<&FileCursor>, since_ms: i64) -> Option<Stamp> {
    let meta = fs::symlink_metadata(path).ok().filter(|m| m.is_file())?;
    let stamp = Stamp::new(&meta)?;
    let mtime = stamp.modified.duration_since(UNIX_EPOCH);
    if cursor.is_none() && mtime.map_or(0, |d| d.as_millis() as i64) < since_ms {
        return None;
    }
    (stamp.committed(cursor) || path.canonicalize().ok()?.file_name() == path.file_name())
        .then_some(stamp)
}

fn archive(dir: &Path, number: u64) -> PathBuf {
    dir.join(format!("events.{number}.jsonl"))
}

impl Position {
    /// Whether every link that led here is still in place. An unrelated change
    /// to the directory must not restart a long chain, but a deleted, moved or
    /// replaced journal must detach what lies behind it.
    fn valid(&self, dir: &Path, now: &Chain, offsets: &HashMap<String, FileCursor>) -> bool {
        now.head.grew_from(&self.chain.head)
            && (now.directory == self.chain.directory
                || self.links.iter().all(|&(high, low)| {
                    (low..=high).all(|n| {
                        let path = archive(dir, n);
                        let cursor = offsets.get(path.to_string_lossy().as_ref());
                        cursor.is_some_and(|c| {
                            journal(&path, cursor, 0).is_some_and(|now| {
                                c.identity == Some(now.identity) && now.size >= c.offset
                            })
                        })
                    })
                }))
    }
}

fn follow(links: &mut Vec<(u64, u64)>, number: u64) {
    // At the limit a run also spans a gap. It then fails validation, so a
    // directory change restarts the chain instead of trusting it.
    let full = links.len() == CACHE_LIMIT;
    match links.last_mut() {
        Some((_, low)) if full || *low == number + 1 => *low = number,
        _ => links.push((number, number)),
    }
}

/// The predecessor named by the first line, or `None` if it cannot be read.
fn probe(path: &Path, sid: &str, stamp: &Stamp) -> Option<Option<u64>> {
    let (file, opened, _) = open_checked(path, None, true).ok()?;
    if identity_of(&opened) != stamp.identity {
        return None;
    }
    let mut line = vec![];
    BufReader::new(file.take(HEADER_BYTES))
        .read_until(b'\n', &mut line)
        .ok()?;
    Some(
        line.ends_with(b"\n")
            .then(|| predecessor(&line, sid))
            .flatten(),
    )
}

fn group(id: &str, path: PathBuf, is_main: bool) -> (String, Vec<TranscriptFile>) {
    (id.to_owned(), vec![TranscriptFile { path, is_main }])
}

impl Journals {
    fn discover(
        &mut self,
        state: &Path,
        offsets: &HashMap<String, FileCursor>,
        since_ms: i64,
        visits: &mut Vec<Visit>,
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
        if start.is_none() {
            self.completed.retain(|id, _| ids.binary_search(id).is_ok());
        }
        let from = start
            .as_ref()
            .map_or(0, |s| ids.partition_point(|id| *id < s.sid));
        let (before, rest) = ids.split_at(from);
        let mut groups = vec![];
        // Heads outside this page's work, whether or not they are cached.
        let mut hot = vec![];
        for (i, id) in rest.iter().chain(before).enumerate() {
            // The next backfill page follows at once, so the last one can
            // collect the heads. Later pages wait for a rescan and need them all.
            if self.next.is_some() && !self.caught_up {
                break;
            }
            let dir = state.join(id);
            let Some(directory) = fs::symlink_metadata(&dir)
                .ok()
                .filter(|m| m.is_dir())
                .and_then(|m| Stamp::new(&m))
            else {
                continue;
            };
            let head = dir.join("events.jsonl");
            let cursor = offsets.get(head.to_string_lossy().as_ref());
            let Some(stamp) = journal(&head, cursor, since_ms) else {
                continue;
            };
            // The tailer would neither read nor keep polling a fully read head
            // outside its hot window, so spare it the repeated checks.
            let cold = stamp.committed(cursor)
                && stamp.modified.elapsed().is_ok_and(|age| age > HOT_WINDOW);
            let mut poll = (!cold).then(|| group(id, head.clone(), true));
            // An unchanged directory means unchanged names and archives.
            if let Some(done) = self.completed.get_mut(id)
                && done.directory == directory
                && stamp.grew_from(&done.head)
            {
                done.head = stamp;
                hot.extend(poll);
                continue;
            }
            if i >= rest.len() || self.next.is_some() {
                hot.extend(poll);
                continue;
            }
            self.completed.remove(id);
            let chain = Chain {
                directory,
                head: stamp,
            };
            let (mut number, mut links, settled) = start
                .as_ref()
                .filter(|s| s.sid == *id && s.valid(&dir, &chain, offsets))
                .map_or((None, vec![], true), |s| {
                    (s.number, s.links.clone(), s.settled)
                });
            if number.is_some() {
                hot.extend(poll.take());
            }
            loop {
                let path = number.map_or_else(|| head.clone(), |n| archive(&dir, n));
                let cursor = offsets.get(path.to_string_lossy().as_ref());
                let Some(stamp) = (match number {
                    None => Some(stamp),
                    Some(_) => journal(&path, cursor, since_ms),
                }) else {
                    break;
                };
                let position = Position {
                    sid: id.clone(),
                    chain,
                    number,
                    links: links.clone(),
                    settled,
                };
                if visits.len() == PAGE {
                    if number.is_none() {
                        hot.extend(poll.take());
                    }
                    self.next = Some(position);
                    break;
                }
                let previous = probe(&path, id, &stamp);
                if !stamp.committed(cursor) {
                    groups.push(group(id, path.clone(), number.is_none()));
                } else if number.is_none() {
                    hot.extend(poll.take());
                }
                let next = previous
                    .flatten()
                    .filter(|n| number.is_none_or(|current| *n < current));
                visits.push(Visit {
                    path,
                    stamp,
                    position,
                    end: previous.is_some() && next.is_none(),
                });
                if next.is_none() {
                    break;
                }
                if let Some(current) = number {
                    follow(&mut links, current);
                }
                number = next;
            }
        }
        groups.extend(hot);
        Ok(groups)
    }

    fn finish(
        &mut self,
        mut visits: Vec<Visit>,
        offsets: &HashMap<String, FileCursor>,
        batch: &PollBatch,
    ) {
        if visits.is_empty() {
            return;
        }
        // Continue just after the last file read when the budget ran out.
        if batch.more
            && let Some(last) = batch.files.last()
            && let Some(i) = visits.iter().position(|v| v.path == Path::new(&last.path))
            && let Some(v) = visits.drain(i + 1..).next()
        {
            self.next = Some(v.position);
        }
        let settled = |sid: &str| {
            visits.iter().filter(|v| v.position.sid == sid).all(|v| {
                let key = v.path.to_string_lossy();
                v.position.settled
                    && (v.stamp.committed(offsets.get(key.as_ref()))
                        || v.stamp
                            .committed(batch.files.iter().find(|f| f.path == key)))
            })
        };
        if let Some(next) = &mut self.next {
            next.settled = settled(&next.sid);
            // Replaced between its probe and its read: the link is stale.
            if visits.iter().any(|v| {
                v.position.sid == next.sid
                    && batch.files.iter().any(|f| {
                        v.path == Path::new(&f.path) && f.identity != Some(v.stamp.identity)
                    })
            }) {
                next.number = None;
                next.links.clear();
                next.settled = true;
            }
        }
        for Visit { position: p, .. } in visits.iter().filter(|v| v.end) {
            if self.completed.len() < CACHE_LIMIT && settled(&p.sid) {
                self.completed.insert(p.sid.clone(), p.chain);
            }
        }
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
        let mut visits = vec![];

        (batch.files, batch.more) = self.tail.poll(
            &HashSet::new(),
            offsets,
            since_ms,
            || {
                self.journals
                    .discover(&state, offsets, since_ms, &mut visits)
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
        self.journals.finish(visits, offsets, &batch);
        // Once caught up, the remaining pages only recheck links and wait for
        // the next rescan. Unread archives are a new backfill.
        let behind = self.journals.next.is_some()
            && (!self.journals.caught_up
                || batch
                    .files
                    .iter()
                    .any(|f| !f.path.ends_with("/events.jsonl")));
        self.journals.caught_up = !behind;
        batch.more |= behind;
        self.tail.finish_linked_scan(batch.more);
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
    // The tests below use PAGE = 4 and CACHE_LIMIT = 8.
    fn sid(n: usize) -> String {
        format!("{n:08}-1111-4222-8333-444444444444")
    }

    fn record(n: usize) -> String {
        let line = serde_json::json!({
            "type":"session.shutdown","id":sid(n),"timestamp":"2026-11-17T09:00:01Z",
            "data":{"sessionStartTime":1794906000000i64,"shutdownType":"routine",
                "modelMetrics":{"test":{"usage":{"inputTokens":10,"outputTokens":n,"cacheReadTokens":0,"cacheWriteTokens":0}}}}
        });
        format!("{line}\n")
    }

    /// A session whose oldest of `archives` numbered journals holds `text`.
    fn session(root: &Path, id: usize, archives: usize, text: &str) -> PathBuf {
        let dir = root.join("session-state").join(sid(id));
        fs::create_dir_all(&dir).unwrap();
        let mut text = text.to_owned();
        for n in 1..=archives {
            let name = format!("events.{n}.jsonl");
            fs::write(dir.join(&name), text).unwrap();
            let link = serde_json::json!({
                "type":"session.journal_link","id":sid(0),"timestamp":"2026-11-17T09:00:00Z",
                "parentId":null,"data":{"version":1,"sessionId":sid(id),"previousFile":name}
            });
            text = format!("{link}\n");
        }
        fs::write(dir.join("events.jsonl"), text).unwrap();
        dir
    }

    fn append(path: &Path, text: &str) {
        use std::io::Write;
        let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    struct Run {
        _dir: tempfile::TempDir,
        root: PathBuf,
        adapter: CopilotAdapter,
        offsets: HashMap<String, FileCursor>,
        since_ms: i64,
    }

    impl Run {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let root = dir.path().canonicalize().unwrap();
            Self {
                adapter: CopilotAdapter::new(root.clone()).with_rescan_interval(Duration::ZERO),
                offsets: HashMap::new(),
                since_ms: 0,
                root,
                _dir: dir,
            }
        }

        /// Output tokens found by one poll, and whether more is pending.
        fn poll(&mut self) -> (Vec<u64>, bool) {
            let batch = self.adapter.poll(&self.offsets, self.since_ms).unwrap();
            assert!(batch.files.len() <= PAGE);
            for f in batch.files {
                self.offsets.insert(f.path.clone(), f);
            }
            let found = batch.events.iter().map(|e| e.usage.output).collect();
            (found, batch.more)
        }

        fn drain(&mut self, polls: usize) -> Vec<u64> {
            let mut found = vec![];
            for _ in 0..polls {
                let (events, more) = self.poll();
                found.extend(events);
                if !more {
                    return found;
                }
            }
            panic!("still indexing after {polls} polls: {found:?}");
        }
    }

    #[test]
    fn directory_churn_cannot_stall_a_chain_longer_than_the_cache() {
        for every in [1, CACHE_LIMIT / PAGE + 1] {
            let mut run = Run::new();
            let dir = session(&run.root, 1, 0, &record(99));
            // A cursor of an archive that is no longer linked proves nothing.
            fs::rename(dir.join("events.jsonl"), dir.join("events.50.jsonl")).unwrap();
            session(&run.root, 1, 1, "\n");
            let head = dir.join("events.jsonl");
            let linked = fs::read_to_string(&head)
                .unwrap()
                .replace("events.1.", "events.50.");
            fs::write(&head, linked).unwrap();
            assert_eq!(run.drain(2), [99]);
            fs::remove_file(dir.join("events.50.jsonl")).unwrap();

            session(&run.root, 1, 30, &record(1));
            session(&run.root, 2, 0, &record(2));
            let mut found = vec![];
            for i in 0..9 {
                let (events, more) = run.poll();
                found.extend(events);
                if !more {
                    break;
                }
                if i % every == 0 {
                    fs::write(dir.join(format!("unrelated-{i}")), "").unwrap();
                    append(&head, "\n");
                }
            }
            found.sort_unstable();
            assert_eq!(found, [1, 2], "every={every}");
        }
    }

    #[test]
    fn all_heads_stay_hot_and_idle_when_journals_exceed_the_cache() {
        for (sessions, archives) in [(CACHE_LIMIT + 1, 0), (30, 0), (3, 5), (12, 5)] {
            let mut run = Run::new();
            for id in 0..sessions {
                session(&run.root, id, archives, "\n");
            }
            run.drain(sessions * (archives + 1) / PAGE + 1);
            // On each page of the maintenance cycle, and between rescans.
            for (interval, polls) in [(0, 20), (60, 3)] {
                run.adapter.tail.rescan_interval = Duration::from_secs(interval);
                for n in 0..polls {
                    assert_eq!(run.poll(), (vec![], false), "idle {sessions}x{archives}");
                    for id in [0, sessions / 2, sessions - 1] {
                        let head = run.root.join("session-state").join(sid(id));
                        append(
                            &head.join("events.jsonl"),
                            &record(1000 * (interval as usize + 1) + 100 * n + id),
                        );
                    }
                    let (found, more) = run.poll();
                    assert_eq!((found.len(), more), (3, false), "{sessions}x{archives}");
                }
            }
            assert!(run.adapter.journals.completed.len() <= CACHE_LIMIT);
        }
    }

    fn set_age(path: &Path, age: Duration) {
        let file = fs::File::open(path).unwrap();
        file.set_modified(SystemTime::now() - age).unwrap();
    }

    #[test]
    fn cold_heads_are_left_out_until_they_change() {
        let old = HOT_WINDOW + Duration::from_secs(60);
        // A few sessions, and more than the cache holds.
        for sessions in [2, CACHE_LIMIT + PAGE + 1] {
            let mut run = Run::new();
            let state = run.root.join("session-state");
            let head = |id| state.join(sid(id)).join("events.jsonl");
            for id in 0..sessions {
                session(&run.root, id, 0, "\n");
                // Before the import: backdating can change the birth time.
                set_age(&head(id), old);
            }
            run.drain(sessions / PAGE + 2);
            let last = sessions - 1;
            let handed_over = |run: &mut Run| {
                let journals = &mut run.adapter.journals;
                let groups = journals.discover(&state, &run.offsets, 0, &mut vec![]);
                groups
                    .unwrap()
                    .into_iter()
                    .map(|(id, _)| id)
                    .collect::<Vec<_>>()
            };
            for _ in 0..4 {
                assert!(handed_over(&mut run).is_empty());
            }
            // The tailer also keeps a head with a future time hot.
            let file = fs::File::open(head(last)).unwrap();
            file.set_modified(SystemTime::now() + old).unwrap();
            assert_eq!(handed_over(&mut run), [sid(last)]);
            set_age(&head(last), old);

            append(&head(last), &record(1));
            assert_eq!(run.poll(), (vec![1], false));

            // Unread data stays reachable when a cold head is rotated.
            append(&head(0), &record(2));
            set_age(&head(0), old);
            let rotated = run.root.join("rotated");
            fs::rename(head(0), &rotated).unwrap();
            let dir = session(&run.root, 0, 1, "");
            fs::rename(&rotated, dir.join("events.1.jsonl")).unwrap();
            set_age(&head(0), old);
            let found: Vec<_> = (0..sessions / PAGE + 2)
                .flat_map(|_| run.poll().0)
                .collect();
            assert_eq!(found, [2]);
        }
    }

    #[test]
    fn an_old_head_is_skipped_only_while_it_has_no_cursor() {
        let day = Duration::from_secs(24 * 60 * 60);
        let mut run = Run::new();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        for id in 1..=2 {
            let head = session(&run.root, id, 0, &record(id)).join("events.jsonl");
            set_age(&head, 3 * day);
            if id == 1 {
                assert_eq!(run.drain(2), [1]);
                append(&head, &record(3));
                set_age(&head, 3 * day);
            }
        }
        run.since_ms = (now - day).as_millis() as i64;
        assert_eq!(run.drain(2), [3]);
        assert_eq!(run.poll(), (vec![], false));
        assert_eq!(run.offsets.len(), 1);
    }

    #[test]
    fn changed_links_detach_the_rest_of_a_chain_between_pages() {
        for change in ["delete", "move", "replace", "symlink", "directory"] {
            let mut run = Run::new();
            let dir = session(&run.root, 1, 30, &record(1));
            session(&run.root, 2, 0, &record(2));
            for _ in 0..4 {
                assert_eq!(run.poll(), (vec![], true));
                fs::write(dir.join("unrelated"), "").unwrap();
                fs::remove_file(dir.join("unrelated")).unwrap();
            }
            let path = dir.join("events.25.jsonl");
            let moved = dir.join("moved");
            match change {
                "delete" => fs::remove_file(&path).unwrap(),
                "directory" => {
                    fs::rename(&dir, run.root.join("moved")).unwrap();
                    session(&run.root, 1, 0, &record(3));
                }
                _ => {
                    fs::rename(&path, &moved).unwrap();
                    if change == "replace" {
                        fs::write(&path, record(3)).unwrap();
                    } else if change == "symlink" {
                        std::os::unix::fs::symlink(&moved, &path).unwrap();
                    }
                }
            }
            let expected = match change {
                "replace" | "directory" => vec![3, 2],
                _ => vec![2],
            };
            assert_eq!(run.drain(4), expected, "{change}");
            assert!(!run.offsets.keys().any(|p| p.ends_with("events.1.jsonl")));
        }
    }

    #[test]
    fn an_archive_replaced_between_probe_and_read_restarts_the_chain() {
        let mut run = Run::new();
        let dir = session(&run.root, 1, 30, &record(1));
        let path = dir.join("events.29.jsonl");
        let mut visits = vec![];
        let state = run.root.join("session-state");
        let journals = &mut run.adapter.journals;
        journals
            .discover(&state, &run.offsets, 0, &mut visits)
            .unwrap();
        fs::rename(&path, dir.join("moved")).unwrap();
        fs::write(&path, record(3)).unwrap();
        // What the tailer then reads and commits.
        let files: Vec<_> = visits
            .iter()
            .map(|v| {
                let meta = fs::metadata(&v.path).unwrap();
                FileCursor {
                    path: v.path.to_string_lossy().into_owned(),
                    offset: meta.len(),
                    identity: Some(identity_of(&meta)),
                }
            })
            .collect();
        let batch = PollBatch {
            provider: Provider::Copilot,
            files: files.clone(),
            sessions: vec![],
            events: vec![],
            more: true,
            rate_limits: None,
        };
        journals.finish(visits, &run.offsets, &batch);
        run.offsets
            .extend(files.into_iter().map(|f| (f.path.clone(), f)));
        run.drain(3);
        assert!(!run.offsets.keys().any(|p| p.ends_with("events.1.jsonl")));
        assert_eq!(run.offsets.len(), 4);
    }

    #[test]
    fn an_unfinished_archive_on_an_earlier_page_is_rechecked_without_a_restart() {
        let mut run = Run::new();
        let dir = session(&run.root, 1, 10, "\n");
        let path = dir.join("events.9.jsonl");
        append(&path, record(1).trim_end());
        assert!(run.drain(4).is_empty());
        assert!(run.adapter.journals.completed.is_empty());
        append(&path, "\n");
        let found: Vec<_> = (0..4).flat_map(|_| run.poll().0).collect();
        assert_eq!(found, [1]);
        // Finished chains are cached. A new link is still followed.
        run.drain(4);
        assert_eq!(run.adapter.journals.completed.len(), 1);
        fs::rename(dir.join("events.jsonl"), dir.join("events.11.jsonl")).unwrap();
        append(&dir.join("events.11.jsonl"), &record(2));
        let mut head = fs::read_to_string(dir.join("events.11.jsonl")).unwrap();
        head.truncate(head.find('\n').unwrap() + 1);
        fs::write(
            dir.join("events.jsonl"),
            head.replace("events.10.", "events.11."),
        )
        .unwrap();
        assert_eq!(run.drain(4), [2]);
    }

    #[test]
    fn traversed_links_stay_bounded_and_untrusted_past_the_limit() {
        let mut links = vec![];
        for n in (1..=100).rev() {
            follow(&mut links, n);
        }
        assert_eq!(links, [(100, 1)]);
        links.clear();
        for n in (1..=100).rev() {
            follow(&mut links, n * 2);
        }
        assert_eq!(links.len(), CACHE_LIMIT);
        assert_eq!(links.last(), Some(&(186, 2)));
    }
}
