//! Token-leak counts for one session, ported from Token Furnace
//! (`sources/agent-source.ts`, `sources/claude.ts`, `sources/codex.ts`).
//!
//! They come from the same bounded tail read the Active agents row already
//! does, so a long session counts only its recent part. That can only hide a
//! leak, never invent one. Message text is classified here and dropped.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::sessions::MAX_LINE;
use super::tail::{has, lines};

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Leaks {
    /// File and log reads the session ran itself (Read/Grep/Glob, cat, grep, sed -n, …).
    pub reads: u32,
    /// Teammate, task and cross-session messages: each one wakes a full-context turn.
    pub wakeups: u32,
    /// Model turns.
    pub turns: u32,
    /// Prompts a person typed.
    pub prompts: u32,
}

/// What a user record is: a person's prompt, a wakeup, or neither (harness noise).
#[derive(Debug, PartialEq, Eq)]
enum Prompt {
    Human,
    Wake,
}

fn classify(text: &str) -> Option<Prompt> {
    if [
        "<teammate-message",
        "<task-notification",
        "<cross-session-message",
    ]
    .iter()
    .any(|tag| text.contains(tag))
    {
        return Some(Prompt::Wake);
    }
    let body = text.trim_start();
    if body.is_empty()
        || body.starts_with('<')
        || body.starts_with("This session is being continued")
        || body.starts_with("Base directory for this skill")
    {
        return None;
    }
    Some(Prompt::Human)
}

impl Leaks {
    fn prompt(&mut self, text: &str) {
        match classify(text) {
            Some(Prompt::Human) => self.prompts += 1,
            Some(Prompt::Wake) => self.wakeups += 1,
            None => {}
        }
    }
}

/// A tool or shell command that reads files or logs into the caller's own context.
fn is_read(name: Option<&str>, command: &str) -> bool {
    if name.is_some_and(|n| ["read", "grep", "glob"].contains(&n.to_ascii_lowercase().as_str())) {
        return true;
    }
    const UNIX: &[&str] = &[
        "sed -n",
        "grep",
        "rg",
        "cat",
        "head",
        "tail",
        "awk",
        "jq",
        "find",
        "python -c",
        "python3 -c",
        "python -",
        "python3 -",
    ];
    const WINDOWS: &[&str] = &["get-content", "select-string", "gc", "type", "sls"];
    let word = |seg: &str, w: &str| {
        seg.strip_prefix(w)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))
    };
    command
        .split(['&', '|', ';', '\n'])
        .map(str::trim)
        .any(|seg| {
            let lower = seg.to_ascii_lowercase();
            UNIX.iter().any(|w| word(seg, w)) || WINDOWS.iter().any(|w| word(&lower, w))
        })
}

// --- Claude Code ---------------------------------------------------------

#[derive(Deserialize)]
struct ClaudeLine {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(rename = "isMeta")]
    is_meta: Option<bool>,
    message: Option<ClaudeMessage>,
}

#[derive(Deserialize)]
struct ClaudeMessage {
    id: Option<String>,
    usage: Option<Value>,
    content: Option<Value>,
}

pub(super) fn claude(tail: &[u8], skip_first: bool) -> Leaks {
    let mut leaks = Leaks::default();
    // One reply is written as several records (one per block) with the same id.
    let mut replies = HashSet::new();
    let mut calls = HashSet::new();
    for raw in lines(tail, skip_first) {
        let user = has(raw, b"\"type\":\"user\"") && !has(raw, b"\"tool_result\"");
        if raw.len() > MAX_LINE || !(user || has(raw, b"\"type\":\"assistant\"")) {
            continue;
        }
        let Ok(line) = serde_json::from_slice::<ClaudeLine>(raw) else {
            continue;
        };
        let Some(message) = line.message else {
            continue;
        };
        let blocks = message.content.as_ref().and_then(Value::as_array);
        match line.kind.as_deref() {
            Some("assistant") => {
                if message.usage.is_some() && message.id.is_none_or(|id| replies.insert(id)) {
                    leaks.turns += 1;
                }
                for call in blocks.into_iter().flatten() {
                    if call.get("type").and_then(Value::as_str) != Some("tool_use")
                        || !call
                            .get("id")
                            .and_then(Value::as_str)
                            .is_none_or(|id| calls.insert(id.to_string()))
                    {
                        continue;
                    }
                    let name = call.get("name").and_then(Value::as_str);
                    let command = call.pointer("/input/command").and_then(Value::as_str);
                    if is_read(name, command.unwrap_or_default()) {
                        leaks.reads += 1;
                    }
                }
            }
            Some("user") if line.is_meta != Some(true) => {
                let text = match &message.content {
                    Some(Value::String(text)) => text.clone(),
                    _ => texts(blocks),
                };
                leaks.prompt(&text);
            }
            _ => {}
        }
    }
    leaks
}

/// The text blocks of a message, joined.
fn texts(blocks: Option<&Vec<Value>>) -> String {
    blocks
        .into_iter()
        .flatten()
        .filter_map(|b| b.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
}

// --- Codex ---------------------------------------------------------------

pub(super) fn codex(tail: &[u8], skip_first: bool) -> Leaks {
    let mut leaks = Leaks::default();
    // Codex logs a prompt twice (event_msg and response_item) in new versions,
    // once in old ones: count the events when there are any.
    let mut items = Leaks::default();
    let mut last_total = None;
    for raw in lines(tail, skip_first) {
        if raw.len() > MAX_LINE
            || !(has(raw, b"_call\"")
                || has(raw, b"\"user_message\"")
                || has(raw, b"\"role\":\"user\"")
                || has(raw, b"\"token_count\""))
        {
            continue;
        }
        let Ok(line) = serde_json::from_slice::<Value>(raw) else {
            continue;
        };
        let Some(payload) = line.get("payload") else {
            continue;
        };
        match payload.get("type").and_then(Value::as_str) {
            Some("function_call" | "custom_tool_call") => {
                if codex_reads(payload) {
                    leaks.reads += 1;
                }
            }
            Some("user_message") => {
                leaks.prompt(
                    payload
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                );
            }
            Some("message") if payload.get("role").and_then(Value::as_str) == Some("user") => {
                items.prompt(&texts(payload.get("content").and_then(Value::as_array)));
            }
            Some("token_count") => {
                let total = payload
                    .pointer("/info/total_token_usage/total_tokens")
                    .and_then(Value::as_u64);
                // A quota update can repeat the last turn's running total.
                if total.is_some() && total != last_total {
                    leaks.turns += 1;
                    last_total = total;
                }
            }
            _ => {}
        }
    }
    if leaks.prompts + leaks.wakeups == 0 {
        leaks.prompts = items.prompts;
        leaks.wakeups = items.wakeups;
    }
    leaks
}

/// Whether one Codex tool call ran a read: its `cmd`/`command` is a string or an argv list.
fn codex_reads(payload: &Value) -> bool {
    let raw = payload.get("arguments").or_else(|| payload.get("input"));
    let parsed = raw
        .and_then(Value::as_str)
        .and_then(|s| serde_json::from_str::<Value>(s).ok());
    let command = parsed
        .as_ref()
        .and_then(|a| a.get("cmd").or_else(|| a.get("command")))
        .or(raw);
    match command {
        Some(Value::String(text)) => is_read(None, text),
        Some(Value::Array(args)) => args
            .iter()
            .filter_map(Value::as_str)
            .any(|a| is_read(None, a)),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_match_token_furnace() {
        for yes in [
            "cat src/a.rs",
            "cd x && sed -n 1,40p f",
            "ls; grep -rn foo .",
            "git log | head -5",
            "python3 -c 'print(1)'",
            "Get-Content a.txt",
            "rg needle",
        ] {
            assert!(is_read(None, yes), "{yes}");
        }
        for no in [
            "cargo test",
            "npm run check",
            "catalog list",
            "grepx",
            "echo cat",
            "",
        ] {
            assert!(!is_read(None, no), "{no}");
        }
        assert!(is_read(Some("Read"), ""));
        assert!(is_read(Some("glob"), ""));
        assert!(!is_read(Some("Edit"), "apply"));
    }

    #[test]
    fn prompts_and_wakeups_are_told_apart() {
        assert_eq!(classify("fix the bug"), Some(Prompt::Human));
        assert_eq!(
            classify("<task-notification>done</task-notification>"),
            Some(Prompt::Wake)
        );
        assert_eq!(classify("x <teammate-message from=a>"), Some(Prompt::Wake));
        assert_eq!(classify("<command-name>/clear</command-name>"), None);
        assert_eq!(
            classify("This session is being continued from a previous one"),
            None
        );
        assert_eq!(classify("   "), None);
    }

    #[test]
    fn claude_counts_unique_replies_reads_and_prompts() {
        let tail = [
            r#"{"type":"user","message":{"content":"fix it"}}"#,
            r#"{"type":"user","isMeta":true,"message":{"content":"caveat"}}"#,
            r#"{"type":"assistant","message":{"id":"m1","usage":{},"content":[{"type":"tool_use","id":"t1","name":"Read","input":{}}]}}"#,
            r#"{"type":"assistant","message":{"id":"m1","usage":{},"content":[{"type":"tool_use","id":"t2","name":"Bash","input":{"command":"grep -n x f"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"cat"}]}}"#,
            r#"{"type":"user","message":{"content":[{"type":"text","text":"<task-notification>x"}]}}"#,
            r#"{"type":"assistant","message":{"id":"m2","usage":{},"content":[{"type":"tool_use","id":"t3","name":"Bash","input":{"command":"cargo test"}}]}}"#,
        ]
        .join("\n");
        let leaks = claude(tail.as_bytes(), false);
        assert_eq!(
            leaks,
            Leaks {
                reads: 2,
                wakeups: 1,
                turns: 2,
                prompts: 1
            }
        );
    }

    #[test]
    fn codex_counts_calls_turns_and_prefers_prompt_events() {
        let tail = [
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"do it"}]}}"#,
            r#"{"type":"event_msg","payload":{"type":"user_message","message":"do it"}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"exec_command","arguments":"{\"cmd\":\"sed -n 1,9p a\"}"}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"shell","arguments":"{\"command\":[\"bash\",\"-lc\",\"cat a\"]}"}}"#,
            r#"{"type":"response_item","payload":{"type":"custom_tool_call","name":"apply_patch","input":"*** Begin Patch"}}"#,
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":10}}}}"#,
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":10}}}}"#,
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":25}}}}"#,
        ]
        .join("\n");
        let leaks = codex(tail.as_bytes(), false);
        assert_eq!(
            leaks,
            Leaks {
                reads: 2,
                wakeups: 0,
                turns: 2,
                prompts: 1
            }
        );
        // Old logs have only the response item.
        let old = codex(tail.lines().next().unwrap_or_default().as_bytes(), false);
        assert_eq!(old.prompts, 1);
    }
}
