//! What an agent's transcript says never leaves its adapter: every field that
//! can hold content carries `MARKER`, and nothing an adapter returns may show it.
//! OpenCode, Goose and Copilot have the same check in their own tests.
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use agentpulse_core::AgentAdapter;
use agentpulse_telemetry::{
    ClaudeCodeAdapter, CodexAdapter, GeminiAdapter, GrokAdapter, QwenAdapter,
};

const MARKER: &str = "SYNTHETIC-PRIVATE-7f3a";
const THREAD: &str = "019a0000-0000-7000-8000-000000000001";

fn check(
    file: &str,
    lines: &[&str],
    events: usize,
    adapter: impl Fn(&Path) -> Box<dyn AgentAdapter>,
) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text = lines.join("\n").replace("MARK", MARKER) + "\n";
    assert!(text.contains(MARKER));
    fs::write(&path, text).unwrap();
    let mut a = adapter(dir.path());
    let batch = a.poll(&HashMap::new(), 0).unwrap();
    // Timestamps come only from parsed records, so a skipped file can't pass.
    let parsed = batch.sessions.iter().any(|s| !s.timestamps_ms.is_empty());
    assert!(parsed, "{file} was not parsed");
    assert_eq!(batch.events.len(), events, "{file}");
    let shown = format!("{batch:?} {:?}", a.live_sessions().unwrap());
    assert!(!shown.contains(MARKER), "{file}: {shown}");
}

#[test]
fn claude_code_content_stays_out() {
    check(
        "projects/-synthetic-proj/s.jsonl",
        &[
            r#"{"type":"user","timestamp":"2026-11-13T02:00:01Z","cwd":"/synthetic/proj","message":{"role":"user","content":"MARK"},"toolUseResult":{"stdout":"MARK"}}"#,
            r#"{"type":"assistant","timestamp":"2026-11-13T02:00:02Z","cwd":"/synthetic/proj","message":{"id":"m","model":"claude-test","content":[{"type":"text","text":"MARK"},{"type":"tool_use","name":"MARK","input":{"command":"MARK"}}],"usage":{"input_tokens":2,"output_tokens":3}}}"#,
            r#"{"type":"summary","summary":"MARK","timestamp":"2026-11-13T02:00:03Z"}"#,
        ],
        1,
        |root| Box::new(ClaudeCodeAdapter::new(root.into())),
    );
}

#[test]
fn codex_content_stays_out() {
    let meta = format!(
        r#"{{"timestamp":"2026-11-13T02:00:01.000Z","type":"session_meta","payload":{{"id":"{THREAD}","session_id":"{THREAD}","cwd":"/synthetic/proj","base_instructions":{{"text":"MARK"}}}}}}"#
    );
    let usage = format!(
        r#"{{"timestamp":"2026-11-13T02:00:04.000Z","type":"token_usage_record","payload":{{"session_id":"{THREAD}","turn_id":"t","response_id":"r","note":"MARK","usage":{{"input_tokens":5,"cached_input_tokens":0,"output_tokens":1}}}}}}"#
    );
    check(
        &format!("sessions/2026/11/13/rollout-2026-11-13T02-00-00-{THREAD}.jsonl"),
        &[
            &meta,
            r#"{"timestamp":"2026-11-13T02:00:02.000Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"MARK"}]}}"#,
            r#"{"timestamp":"2026-11-13T02:00:03.000Z","type":"event_msg","payload":{"type":"agent_message","message":"MARK"}}"#,
            &usage,
        ],
        1,
        |root| {
            let root = fs::canonicalize(root).unwrap();
            Box::new(CodexAdapter::new(root).with_open_files(Vec::new))
        },
    );
}

#[test]
fn qwen_content_stays_out() {
    check(
        "projects/-synthetic-proj/chats/s.jsonl",
        &[
            r#"{"uuid":"u","sessionId":"s","timestamp":"2026-11-17T09:00:01Z","type":"user","cwd":"/synthetic/proj","message":{"parts":[{"text":"MARK"}]}}"#,
            r#"{"uuid":"a","sessionId":"s","timestamp":"2026-11-17T09:00:02Z","type":"assistant","model":"q","note":"MARK","usageMetadata":{"promptTokenCount":2,"candidatesTokenCount":3},"message":{"parts":[{"text":"MARK"}]}}"#,
            r#"{"uuid":"t","sessionId":"s","timestamp":"2026-11-17T09:00:03Z","type":"tool_result","toolCallResult":{"resultDisplay":"MARK"}}"#,
        ],
        1,
        |root| Box::new(QwenAdapter::new(root.into())),
    );
}

#[test]
fn gemini_content_stays_out() {
    check(
        "tmp/project/chats/s.jsonl",
        &[
            r#"{"sessionId":"s","startTime":"2026-11-17T09:00:00Z","kind":"main","summary":"MARK"}"#,
            r#"{"id":"u","timestamp":"2026-11-17T09:00:01Z","type":"user","content":[{"text":"MARK"}]}"#,
            r#"{"id":"a","timestamp":"2026-11-17T09:00:02Z","type":"gemini","model":"g","content":"MARK","thoughts":[{"subject":"MARK"}],"toolCalls":[{"args":{"command":"MARK"}}],"tokens":{"input":2,"output":3}}"#,
        ],
        1,
        |root| Box::new(GeminiAdapter::new(root.into())),
    );
}

#[test]
fn grok_content_stays_out() {
    let grok = |root: &Path| -> Box<dyn AgentAdapter> {
        let root = fs::canonicalize(root).unwrap();
        Box::new(GrokAdapter::new(root).with_open_files(Vec::new))
    };
    // The event log alone gives a session but no usage events.
    check(
        "sessions/%2Fsynthetic%2Fproj/s/events.jsonl",
        &[
            r#"{"ts":"2026-11-17T09:00:01Z","type":"turn_started","message":"MARK","tool_name":"MARK"}"#,
            r#"{"ts":"2026-11-17T09:00:02Z","type":"error","error_message":"MARK","message":"MARK"}"#,
        ],
        0,
        grok,
    );
    check(
        "sessions/%2Fsynthetic%2Fproj/s/usage.json",
        &[
            r#"{"message":"MARK","updatedAt":"2026-11-17T09:00:03Z","turns":[{"turnNumber":1,"message":"MARK","endedAt":"2026-11-17T09:00:03Z","primaryModelId":"g","modelUsage":{"g":{"message":"MARK","inputTokens":2,"outputTokens":3}}}]}"#,
        ],
        1,
        grok,
    );
}
