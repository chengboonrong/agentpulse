//! Synthetic event envelopes only. All directories are local to each test.
#![expect(clippy::disallowed_types, reason = "builds synthetic records")]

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

fn link(sid: &str, previous: &str) -> String {
    format!(
        "{}\n",
        serde_json::json!({
            "type":"session.journal_link", "id":"dddddddd-1111-4222-8333-444444444444",
            "timestamp":"2026-11-17T09:01:00Z", "parentId":null,
            "data":{"version":1,"sessionId":sid,"previousFile":previous}
        })
    )
}

#[test]
fn rotation_recovers_the_same_shutdown_as_an_unrotated_log() {
    for rotated in [false, true] {
        let (_dir, root, path) = setup();
        write(&path, &format!("{IGNORED}{END}"));
        if rotated {
            fs::rename(&path, path.with_file_name("events.1.jsonl")).unwrap();
            let mut replay: serde_json::Value =
                serde_json::from_str(&snapshot(28, 700, 50)).unwrap();
            replay["checkpoint"] = true.into();
            write(&path, &format!("{}{replay}\n", link(SID, "events.1.jsonl")));
        }
        assert_eq!(ingest(&root), 170);
        assert_eq!(ingest(&root), 170);
        let bytes = fs::read(root.join("synthetic.db")).unwrap();
        assert!(!bytes.windows(7).any(|s| s == b"PRIVATE"));
    }
}

#[test]
fn only_the_first_complete_valid_link_can_select_a_predecessor() {
    let (_dir, root, path) = setup();
    let valid = link(SID, "events.1.jsonl");
    write(&path.with_file_name("events.1.jsonl"), END);
    write(&path.with_file_name("events.3.jsonl"), END);
    write(&root.join("session-state/events.1.jsonl"), END);
    let mut heads = vec![
        valid.trim_end().to_owned(),
        valid.replace("\"parentId\":null,", ""),
        format!("{IGNORED}{valid}"),
        link(OTHER, "events.1.jsonl"),
        valid.replace("\"version\":1", "\"version\":2"),
        valid.replace("\"data\":", "\"ephemeral\":true,\"data\":"),
        valid.replace("\"data\":", "\"checkpoint\":true,\"data\":"),
        valid.replace("\"data\":", "\"agentId\":\"PRIVATE\",\"data\":"),
        link(SID, "events.2.jsonl"),
        link(SID, "../events.1.jsonl"),
    ];
    for name in [
        "events.01.jsonl",
        "events.0.jsonl",
        "events.-1.jsonl",
        "events.+1.jsonl",
        "events.18446744073709551616.jsonl",
        "events.1.jsonl.bak",
        "events.jsonl.1",
        "events.１.jsonl",
        "nested/events.1.jsonl",
        "config.json",
    ] {
        write(&path.parent().unwrap().join(name), END);
        heads.push(link(SID, name));
    }
    for head in heads {
        write(&path, &head);
        let b = CopilotAdapter::new(root.clone())
            .poll(&HashMap::new(), 0)
            .unwrap();
        assert!(b.events.is_empty() && b.sessions.is_empty(), "{head}");
        assert!(b.files.iter().all(|f| Path::new(&f.path) == path));
    }
    write(&path.with_file_name("EVENTS.4.JSONL"), END);
    write(&path, &link(SID, "events.4.jsonl"));
    assert!(
        CopilotAdapter::new(root.clone())
            .poll(&HashMap::new(), 0)
            .unwrap()
            .events
            .is_empty()
    );
    write(&path, &valid);
    assert_eq!(ingest(&root), 170);
}

#[test]
fn reachable_archives_respect_since_symlinks_and_deleted_links() {
    let (dir, root, path) = setup();
    let archive = path.with_file_name("events.2.jsonl");
    let outside = dir.path().join("PRIVATE");
    write(&outside, END);
    write(&path, &link(SID, "events.2.jsonl"));
    symlink(&outside, &archive).unwrap();
    let mut a = CopilotAdapter::new(root.clone()).with_rescan_interval(Duration::ZERO);
    let empty = HashMap::new();
    assert!(a.poll(&empty, 0).unwrap().events.is_empty());
    fs::remove_file(&archive).unwrap();
    write(&archive, &format!("{}{END}", link(SID, "events.3.jsonl")));
    write(
        &path.with_file_name("events.3.jsonl"),
        &snapshot(1, 777, 777),
    );
    assert!(a.poll(&empty, i64::MAX).unwrap().is_empty());
    let b = a.poll(&empty, 0).unwrap();
    assert_eq!(b.events.len(), 1);
    assert_eq!(b.files.len(), 2);
    assert!(!serde_json::to_string(&b).unwrap().contains("PRIVATE"));
    fs::remove_file(&archive).unwrap();
    symlink(&outside, &archive).unwrap();
    assert!(a.poll(&empty, 0).unwrap().events.is_empty());
    fs::remove_file(&archive).unwrap();
    write(&archive, END);
    fs::remove_file(&path).unwrap();
    assert!(a.poll(&empty, 0).unwrap().is_empty());
    assert_eq!(fs::read_to_string(&outside).unwrap(), END);
}

#[test]
fn linked_late_reset_and_fork_use_existing_snapshot_accounting() {
    let (_dir, root, path) = setup();
    let other = root.join("session-state").join(OTHER).join("events.jsonl");
    let first = snapshot(1, 100, 20);
    let reset = snapshot(2, 50, 10);
    let last = snapshot(3, 75, 15).replace("routine", "error");
    write(&path, &format!("{}{last}", link(SID, "events.10.jsonl")));
    assert_eq!(ingest(&root), 90);
    write(
        &path.with_file_name("events.10.jsonl"),
        &format!("{}{reset}{last}", link(SID, "events.2.jsonl")),
    );
    write(&path.with_file_name("events.2.jsonl"), &first);
    assert_eq!(ingest(&root), 210);
    write(
        &other,
        &format!("{}{}", link(OTHER, "events.1.jsonl"), snapshot(4, 110, 22)),
    );
    write(&other.with_file_name("events.1.jsonl"), &first);
    assert_eq!(ingest(&root), 222);
    let store = Store::open(&root.join("synthetic.db")).unwrap();
    let rows = store.sessions_since(P, 0).unwrap();
    assert_eq!(rows.len(), 2);
    let parent = rows.iter().find(|s| s.session_id == SID).unwrap();
    assert!(parent.last_error);
    assert_eq!(parent.unpriced_events, 3);
}

#[test]
fn many_segments_share_budget_even_with_a_continuously_growing_head() {
    let (_dir, root, path) = setup();
    let mut a = CopilotAdapter::new(root).with_read_budget(1);
    let mut offsets = HashMap::new();
    let mut prev = END.to_owned();
    for n in 1..=140 {
        let name = format!("events.{n}.jsonl");
        write(&path.with_file_name(&name), &prev);
        prev = link(SID, &name);
    }
    write(&path, &prev);
    for _ in 0..=140 {
        append(&path, IGNORED);
        let mut b = a.poll(&offsets, 0).unwrap();
        assert!(b.more);
        assert_eq!(b.files.len(), 1);
        let f = b.files.pop().unwrap();
        offsets.insert(f.path.clone(), f);
    }
    assert_eq!(offsets.len(), 141);
    let b = a.poll(&offsets, 0).unwrap();
    assert_eq!(b.files.len(), 1);
    assert_eq!(Path::new(&b.files[0].path), path);
    for f in b.files {
        offsets.insert(f.path.clone(), f);
    }
    let b = a.poll(&offsets, 0).unwrap();
    assert!(b.is_empty());
    let b = a.poll(&offsets, 0).unwrap();
    assert!(b.is_empty() && !b.more);
}

#[test]
fn rotation_mid_backfill_replays_a_renamed_head_and_finishes_an_incomplete_tail() {
    let (_dir, root, path) = setup();
    let mut store = Store::open_in_memory().unwrap();
    let archive = path.with_file_name("events.1.jsonl");
    let early = snapshot(1, 100, 20);
    let late = snapshot(2, 50, 10);
    write(&archive, early.trim_end());
    write(&path, &format!("{}{late}", link(SID, "events.1.jsonl")));
    let mut a = CopilotAdapter::new(root.clone()).with_read_budget(1);
    let batch = a.poll(&store.offsets().unwrap(), 0).unwrap();
    assert!(batch.more);
    store.apply(&batch, &|_| panic!()).unwrap();
    assert_eq!(store.totals_by_provider(0).unwrap()[&P].tokens.total(), 60);
    fs::rename(&path, path.with_file_name("events.5.jsonl")).unwrap();
    write(
        &path,
        &format!("{}{}", link(SID, "events.5.jsonl"), snapshot(3, 75, 15)),
    );
    for _ in 0..4 {
        let b = a.poll(&store.offsets().unwrap(), 0).unwrap();
        store.apply(&b, &|_| panic!()).unwrap();
        if !b.more {
            break;
        }
    }
    assert_eq!(store.totals_by_provider(0).unwrap()[&P].tokens.total(), 90);
    assert_eq!(store.offsets().unwrap().len(), 2);
    append(&archive, "\n");
    let batch = CopilotAdapter::new(root)
        .poll(&store.offsets().unwrap(), 0)
        .unwrap();
    assert_eq!(batch.files.len(), 1);
    assert_eq!(Path::new(&batch.files[0].path), archive);
    store.apply(&batch, &|_| panic!()).unwrap();
    assert_eq!(store.totals_by_provider(0).unwrap()[&P].tokens.total(), 210);
}

#[test]
fn detached_archives_are_not_polled_from_a_cached_scan() {
    let (_dir, root, path) = setup();
    let mut a = CopilotAdapter::new(root);
    let archive = path.with_file_name("events.1.jsonl");
    write(&archive, IGNORED);
    write(&path, &link(SID, "events.1.jsonl"));
    let b = a.poll(&HashMap::new(), 0).unwrap();
    assert_eq!(b.files.len(), 2);
    fs::remove_file(&path).unwrap();
    append(&archive, END);
    assert!(a.poll(&HashMap::new(), 0).unwrap().is_empty());
}

#[test]
fn plain_heads_stay_hot_across_pages_and_idle_rescans_do_not_index() {
    let (_dir, root, _) = setup();
    let head = |n: usize| {
        root.join("session-state")
            .join(format!("{n:08}-1111-4222-8333-444444444444/events.jsonl"))
    };
    for n in 0..400 {
        write(&head(n), IGNORED);
    }
    let mut a = CopilotAdapter::new(root.clone());
    let mut offsets = HashMap::new();
    for _ in 0..5 {
        let b = a.poll(&offsets, 0).unwrap();
        for f in b.files {
            offsets.insert(f.path.clone(), f);
        }
        if !b.more {
            break;
        }
    }
    assert_eq!(offsets.len(), 400);
    for n in [0, 128, 399] {
        append(&head(n), &snapshot((n % 20 + 1) as u32, 10, 2));
    }
    let b = a.poll(&offsets, 0).unwrap();
    let prompt = b.events.len();
    for f in b.files {
        offsets.insert(f.path.clone(), f);
    }
    let mut a = a.with_rescan_interval(Duration::ZERO);
    assert_eq!(prompt, 3);
    for _ in 0..3 {
        let b = a.poll(&offsets, 0).unwrap();
        assert!(b.is_empty() && !b.more);
    }

    // A burst must still page data reads, even on the hot path.
    let mut a = a.with_rescan_interval(Duration::from_secs(60));
    for n in 0..400 {
        append(&head(n), IGNORED);
    }
    let mut updated = 0;
    for _ in 0..6 {
        let b = a.poll(&offsets, 0).unwrap();
        assert!(b.files.len() <= 128);
        updated += b.files.len();
        for f in b.files {
            offsets.insert(f.path.clone(), f);
        }
        if !b.more {
            break;
        }
    }
    assert_eq!(updated, 400);
    let b = a.poll(&offsets, 0).unwrap();
    assert!(b.is_empty() && !b.more);

    // Header rechecks on an already indexed tree are not a backfill.
    let mut a = a.with_rescan_interval(Duration::ZERO);
    for n in 0..129 {
        // Backdating before creation can also change birth time on macOS.
        let file = fs::File::open(head(n)).unwrap();
        let modified = file.metadata().unwrap().modified().unwrap();
        file.set_modified(modified + Duration::from_secs(10))
            .unwrap();
    }
    for _ in 0..2 {
        let b = a.poll(&offsets, 0).unwrap();
        assert!(b.is_empty() && !b.more);
    }
}

#[test]
fn unrelated_directory_changes_cannot_starve_history_or_later_sessions() {
    let (_dir, root, path) = setup();
    let other = root.join("session-state").join(OTHER).join("events.jsonl");
    write(&other, &snapshot(2, 75, 15));
    let mut prev = END.to_owned();
    for n in 1..=140 {
        let name = format!("events.{n}.jsonl");
        write(&path.with_file_name(&name), &prev);
        prev = link(SID, &name);
    }
    write(&path, &prev);
    let mut offsets = HashMap::new();
    for (budget, polls) in [(u64::MAX, 2), (1, 142)] {
        offsets.clear();
        let mut a = CopilotAdapter::new(root.clone()).with_read_budget(budget);
        let mut events = vec![];
        for i in 0..polls {
            let b = a.poll(&offsets, 0).unwrap();
            assert!(b.files.len() <= 128);
            for f in b.files {
                offsets.insert(f.path.clone(), f);
            }
            events.extend(b.events.into_iter().map(|e| e.session_id));
            if !b.more {
                break;
            }
            write(&path.with_file_name(format!("unrelated-{budget}-{i}")), END);
            append(&path, IGNORED);
        }
        assert_eq!(
            (offsets.len(), events),
            (142, vec![SID.to_owned(), OTHER.to_owned()]),
            "budget={budget}"
        );
    }

    // Deleting an actual link during the same backfill must still detach
    // the suffix, even if the missing file was on the previous page.
    let mut a = CopilotAdapter::new(root);
    offsets.clear();
    let first = a.poll(&offsets, 0).unwrap();
    assert!(first.more && first.events.is_empty());
    for f in first.files {
        offsets.insert(f.path.clone(), f);
    }
    fs::remove_file(path.with_file_name("events.100.jsonl")).unwrap();
    let next = a.poll(&offsets, 0).unwrap();
    assert!(!next.more);
    assert_eq!(next.events.len(), 1);
    assert_eq!(next.events[0].session_id, OTHER);
}
