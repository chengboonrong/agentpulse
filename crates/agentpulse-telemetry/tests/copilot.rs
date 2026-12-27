//! Synthetic event envelopes only. All directories are local to each test.
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::Duration;

use agentpulse_core::{AgentAdapter, Provider, TokenUsage};
use agentpulse_storage::Store;
use agentpulse_telemetry::CopilotAdapter;

const P: Provider = Provider::Copilot;
const SID: &str = "aaaaaaaa-1111-4222-8333-444444444444";
const OTHER: &str = "bbbbbbbb-1111-4222-8333-444444444444";
const END: &str = r#"{"type":"session.shutdown","id":"11111111-1111-4222-8333-444444444444","timestamp":"2026-11-17T09:00:23Z","data":{"sessionStartTime":1794906000000,"shutdownType":"routine","currentModel":"PRIVATE","currentTokens":999,"totalNanoAiu":999,"errorReason":"PRIVATE","codeChanges":{"filesModified":["PRIVATE"]},"modelMetrics":{"PRIVATE":{"usage":{"inputTokens":100,"cacheReadTokens":30,"cacheWriteTokens":10,"outputTokens":20,"reasoningTokens":5}},"second":{"usage":{"inputTokens":40,"cacheReadTokens":0,"cacheWriteTokens":0,"outputTokens":10}}}}}
"#;
const IGNORED: &str = r#"{"type":"session.start","data":{"context":{"cwd":"PRIVATE"}}}
{"type":"user.message","data":{"content":"PRIVATE"}}
{"type":"assistant.message","data":{"content":"PRIVATE","outputTokens":999}}
{"type":"tool.execution_start","data":{"arguments":{"command":"PRIVATE"}}}
{"type":"tool.execution_complete","data":{"result":"PRIVATE"}}
{"type":"assistant.usage","data":{"inputTokens":999,"outputTokens":999}}
{"type":"session.usage_checkpoint","data":{"totalNanoAiu":999}}
not JSON PRIVATE
"#;

fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap().join(".copilot");
    let path = root.join("session-state").join(SID).join("events.jsonl");
    (d, root, path)
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn append(path: &Path, text: &str) {
    OpenOptions::new()
        .append(true)
        .open(path)
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
}

#[test]
fn only_shutdown_metadata_survives_partial_appends_and_restart() {
    let (_dir, root, path) = setup();
    let mut adapter = CopilotAdapter::new(root.clone());
    assert_eq!(adapter.provider(), P);
    assert!(adapter.live_sessions().unwrap().is_empty());
    assert!(adapter.poll(&HashMap::new(), 0).unwrap().is_empty());
    write(&path, &format!("{IGNORED}{}", END.trim_end()));
    let b = adapter.poll(&HashMap::new(), 0).unwrap();
    assert!(b.events.is_empty() && b.sessions.is_empty());
    assert_eq!(b.files[0].offset, IGNORED.len() as u64);
    let mut store = Store::open_in_memory().unwrap();
    store.apply(&b, &|_| panic!()).unwrap();
    append(&path, &format!("\n{END}"));
    let mut adapter = CopilotAdapter::new(root);
    let b = adapter.poll(&store.offsets().unwrap(), 0).unwrap();
    assert!(!serde_json::to_string(&b).unwrap().contains("PRIVATE"));
    assert_eq!((b.sessions.len(), b.events.len()), (1, 1));
    assert!(b.rate_limits.is_none());
    let e = &b.events[0];
    assert_eq!(e.session_id, SID);
    assert!(e.model.is_empty() && e.unknown_tier && e.recorded_usd.is_none());
    assert_eq!(
        e.usage,
        TokenUsage {
            input: 110,
            output: 30,
            cache_read: 30,
            ..Default::default()
        }
    );
    let s = &b.sessions[0];
    assert!(s.model.is_none() && s.project_path.is_none() && s.recorded_cost.is_none());
    assert_eq!(s.timestamps_ms, [1794906000000, 1794906023000]);
    assert_eq!(s.last_error, Some(false));
    store.apply(&b, &|_| panic!()).unwrap();
    assert!(
        adapter
            .poll(&store.offsets().unwrap(), 0)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn resumed_totals_only_add_deltas_even_after_rotation_truncation_and_replay() {
    let (_dir, root, path) = setup();
    let mut a = CopilotAdapter::new(root);
    let mut store = Store::open_in_memory().unwrap();
    let poll = |a: &mut CopilotAdapter, store: &mut Store| {
        let batch = a.poll(&store.offsets().unwrap(), 0).unwrap();
        assert_eq!(batch.files.len(), 1);
        store
            .apply(&batch, &|_| panic!("cannot price a summary"))
            .unwrap();
    };
    write(&path, END);
    poll(&mut a, &mut store);
    let later = END
        .replace("11111111-", "22222222-")
        .replace("17T09", "18T09")
        .replace(":100,", ":150,")
        .replace(":20,", ":35,")
        .replace("routine", "error");
    append(&path, &later);
    poll(&mut a, &mut store);
    let replacement = path.with_extension("new");
    write(&replacement, &format!("{later}{END}{later}"));
    fs::rename(replacement, &path).unwrap();
    poll(&mut a, &mut store);
    write(&path, END);
    poll(&mut a, &mut store);
    let rows = store.sessions_since(P, 0).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].tokens.total(), 235);
    assert_eq!((rows[0].active_ms, rows[0].last_error), (0, true));
    assert_eq!((rows[0].priced_events, rows[0].unpriced_events), (0, 2));
    let day = &store.totals_by_provider(1794906023001).unwrap()[&P];
    assert_eq!(
        day.tokens,
        TokenUsage {
            input: 50,
            output: 15,
            ..Default::default()
        }
    );
    assert!(store.session_requests(P, SID).unwrap().is_empty());
    assert!(store.lanes_since(P, 0).unwrap().is_empty());
}

#[test]
fn oversized_partial_line_is_skipped_without_parsing_its_suffix() {
    let (_dir, root, path) = setup();
    let mut a = CopilotAdapter::new(root);
    write(&path, &" ".repeat(1024 * 1024));
    assert!(a.poll(&HashMap::new(), 0).unwrap().is_empty());
    append(&path, &format!("{END}{IGNORED}"));
    let b = a.poll(&HashMap::new(), 0).unwrap();
    assert!(b.events.is_empty() && b.sessions.is_empty());
    assert_eq!(b.files[0].offset, fs::metadata(path).unwrap().len());
}

#[test]
fn malformed_transient_forwarded_and_overlapping_records_do_not_count() {
    let (_dir, root, path) = setup();
    let text = [
        END.replace("session.shutdown", "assistant.usage"),
        END.replace("session.shutdown", "session.usage_checkpoint"),
        END.replace("routine", "unknown"),
        END.replace("11111111-", "PRIVATE-"),
        END.replace("2026-", "9999-"),
        END.replace("2026-", "bad-"),
        END.replace(":100,", ":0,"),
        END.replace(":100,", ":18446744073709551615,"),
        END.replace(":20,", ":-1,"),
        END.replace("\"data\":", "\"ephemeral\":true,\"data\":"),
        END.replace("\"data\":", "\"checkpoint\":true,\"data\":"),
        END.replace("\"data\":", "\"agentId\":\"PRIVATE\",\"data\":"),
    ]
    .concat();
    write(&path, &text);
    let b = CopilotAdapter::new(root).poll(&HashMap::new(), 0).unwrap();
    assert_eq!(b.files[0].offset, text.len() as u64);
    assert!(b.sessions.is_empty() && b.events.is_empty());
}

#[test]
fn discovery_is_exact_and_cached_paths_never_follow_links() {
    let (_dir, root, path) = setup();
    write(&path, END);
    let session = path.parent().unwrap();
    let state = session.parent().unwrap();
    for stray in [
        root.join("config.json"),
        root.join("events.jsonl"),
        state.join("PRIVATE/events.jsonl"),
        session.join("backup.jsonl"),
        session.join("nested/events.jsonl"),
    ] {
        write(&stray, END);
    }
    let empty = HashMap::new();
    let mut a = CopilotAdapter::new(root.clone());
    assert_eq!(a.poll(&empty, 0).unwrap().files.len(), 1);
    for original in [&path as &Path, session, state, &root] {
        let renamed = original.with_extension("moved");
        fs::rename(original, &renamed).unwrap();
        symlink(&renamed, original).unwrap();
        assert!(a.poll(&empty, 0).unwrap().is_empty());
        assert!(
            CopilotAdapter::new(root.clone())
                .poll(&empty, 0)
                .unwrap()
                .is_empty()
        );
        fs::remove_file(original).unwrap();
        fs::rename(renamed, original).unwrap();
    }
    let link = root.with_extension("parent-link");
    symlink(root.parent().unwrap(), &link).unwrap();
    assert!(
        CopilotAdapter::new(link.join(".copilot"))
            .poll(&empty, 0)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn backfill_honors_since_and_shared_read_budget() {
    let (_dir, root, path) = setup();
    write(&path, END);
    write(
        &root.join("session-state").join(OTHER).join("events.jsonl"),
        &END.replace("11111111-", "22222222-"),
    );
    let mut a = CopilotAdapter::new(root)
        .with_read_budget(1)
        .with_rescan_interval(Duration::ZERO);
    assert!(a.poll(&HashMap::new(), i64::MAX).unwrap().is_empty());
    let mut store = Store::open_in_memory().unwrap();
    for id in [SID, OTHER] {
        let b = a.poll(&store.offsets().unwrap(), 0).unwrap();
        assert!(b.more);
        assert_eq!(b.files.len(), 1);
        assert_eq!(b.sessions[0].session_id, id);
        store.apply(&b, &|_| None).unwrap();
    }
    let b = a.poll(&store.offsets().unwrap(), 0).unwrap();
    assert!(b.is_empty() && !b.more);
    assert_eq!(store.totals_by_provider(0).unwrap()[&P].tokens.total(), 340);
}

fn snapshot(n: u32, input: u32, output: u32) -> String {
    format!(
        "{}\n",
        serde_json::json!({
            "id": format!("{n:08}-1111-4222-8333-444444444444"),
            "type": "session.shutdown",
            "timestamp": format!("2026-11-17T09:00:{n:02}Z"),
            "data": {
                "sessionStartTime": 1794906000000i64, "shutdownType": "routine",
                "modelMetrics": {"PRIVATE": {"usage": {
                    "inputTokens": input, "outputTokens": output,
                    "cacheReadTokens": 0, "cacheWriteTokens": 0
                }}}
            }
        })
    )
}

// Reopen both the collector's store and adapter every time.
fn ingest(root: &Path) -> u64 {
    let mut store = Store::open(&root.join("synthetic.db")).unwrap();
    let batch = CopilotAdapter::new(root.to_owned())
        .poll(&store.offsets().unwrap(), 0)
        .unwrap();
    store.apply(&batch, &|_| panic!()).unwrap();
    store.totals_by_provider(0).unwrap()[&P].tokens.total()
}

#[test]
fn reset_reanchors_across_restart_late_ingestion_and_replay() {
    for (first, last, expected) in [(100, (75, 15), 210), (1000, (1050, 30), 2100)] {
        for late in [false, true] {
            let (_dir, root, path) = setup();
            let a = snapshot(1, first, 20);
            let b = snapshot(2, 50, 10);
            let c = snapshot(3, last.0, last.1);
            write(&path, &a);
            assert_eq!(ingest(&root), u64::from(first + 20));
            append(&path, if late { &c } else { &b });
            ingest(&root);
            append(&path, if late { &b } else { &c });
            assert_eq!(ingest(&root), expected, "late={late}");
            append(&path, &format!("{a}{b}{c}"));
            assert_eq!(ingest(&root), expected);
        }
    }
}

#[test]
fn copied_shutdown_is_unique_but_seeds_both_branches_in_either_order() {
    for fork_first in [false, true] {
        let (_dir, root, path) = setup();
        let other = root.join("session-state").join(OTHER).join("events.jsonl");
        let fork = if fork_first { &path } else { &other };
        let shared = snapshot(1, 100, 20);
        write(&path, &shared);
        write(&other, &shared);
        assert_eq!(ingest(&root), 120);
        append(fork, &snapshot(2, 110, 22));
        assert_eq!(ingest(&root), 132);
        append(fork, &shared);
        assert_eq!(ingest(&root), 132);
    }
}

#[test]
fn ambiguous_larger_segment_counts_only_the_increase() {
    let (_dir, root, path) = setup();
    write(&path, &snapshot(1, 100, 20));
    append(&path, &snapshot(2, 110, 22));
    assert_eq!(ingest(&root), 132);
}

#[test]
fn late_copied_history_corrects_the_forks_previously_counted_total() {
    let (_dir, root, path) = setup();
    let fork = root.join("session-state").join(OTHER).join("events.jsonl");
    write(&path, &snapshot(1, 100, 20));
    write(&fork, &snapshot(2, 110, 22));
    assert_eq!(ingest(&root), 252);
    append(&fork, &snapshot(1, 100, 20));
    assert_eq!(ingest(&root), 132);
}
