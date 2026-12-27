//! GitHub Copilot CLI. Only durable shutdown summaries establish a finished
//! session. Per-call assistant.usage is ephemeral and checkpoints overlap.
//! No message, tool, command, path, model name or error text leaves the parser.

use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::Duration;

use agentpulse_core::{
    AgentAdapter, FileCursor, LiveSession, PollBatch, Provider, SessionDelta, TokenUsage,
    UsageEvent,
};
use serde::{Deserialize, de::IgnoredAny};

use crate::tail::{Groups, Tailer, TranscriptFile, ts_ms};

pub struct CopilotAdapter {
    root: PathBuf,
    tail: Tailer,
    now: fn() -> i64,
}

impl CopilotAdapter {
    pub fn new(root: PathBuf) -> Self {
        let mut tail = Tailer::new();
        tail.strict_paths = true;
        Self {
            root,
            tail,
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
        self.tail.read_budget = bytes;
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

fn discover(state: &Path) -> std::io::Result<Groups> {
    let mut groups = vec![];
    for entry in fs::read_dir(state)?.flatten() {
        let Ok(id) = entry.file_name().into_string() else {
            continue;
        };
        if uuid(&id) && entry.file_type().is_ok_and(|t| t.is_dir()) {
            groups.push((
                id,
                vec![TranscriptFile {
                    path: entry.path().join("events.jsonl"),
                    is_main: true,
                }],
            ));
        }
    }
    groups.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    Ok(groups)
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
        (batch.files, batch.more) = self.tail.poll(
            &HashSet::new(),
            offsets,
            since_ms,
            || discover(&state),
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
