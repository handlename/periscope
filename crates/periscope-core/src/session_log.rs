//! Claude Code session logs: each line is `<elapsed ms>\t<stream-json event>`.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogKind {
    Info,
    Text,
    Tool,
    ToolError,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub elapsed_ms: u64,
    pub kind: LogKind,
    pub text: String,
}

const MAX_TEXT: usize = 600;

/// The events of a log worth showing, in order. Lines that are not events, such
/// as a half-written last line, are skipped.
pub fn parse_log(log: &str) -> Vec<LogEntry> {
    let mut entries = Vec::new();
    for line in log.lines() {
        let Some((ms, event)) = line.split_once('\t') else {
            continue;
        };
        let (Ok(elapsed_ms), Ok(event)) = (ms.parse(), serde_json::from_str::<Value>(event)) else {
            continue;
        };
        let mut push = |kind, text: String| {
            entries.push(LogEntry {
                elapsed_ms,
                kind,
                text: clip(text.trim()),
            })
        };
        match event["type"].as_str() {
            Some("system") if event["subtype"] == "init" => push(
                LogKind::Info,
                format!(
                    "session started ({})",
                    event["model"].as_str().unwrap_or("?")
                ),
            ),
            Some("assistant") => {
                for block in blocks(&event) {
                    match block["type"].as_str() {
                        Some("text") => push(LogKind::Text, str_of(&block["text"])),
                        Some("tool_use") => push(LogKind::Tool, tool_call(block)),
                        _ => {}
                    }
                }
            }
            Some("user") => {
                for block in blocks(&event) {
                    if block["type"] == "tool_result" && block["is_error"] == true {
                        push(LogKind::ToolError, tool_result_text(&block["content"]));
                    }
                }
            }
            Some("result") => {
                let failed = event["is_error"] == true
                    || event["subtype"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("error"));
                let mut text = format!(
                    "{} in {:.0} s, {} turns",
                    event["subtype"].as_str().unwrap_or("finished"),
                    event["duration_ms"].as_f64().unwrap_or(0.0) / 1000.0,
                    event["num_turns"].as_u64().unwrap_or(0)
                );
                if let Some(cost) = event["total_cost_usd"].as_f64() {
                    text.push_str(&format!(", ${cost:.2}"));
                }
                push(
                    if failed {
                        LogKind::Failed
                    } else {
                        LogKind::Done
                    },
                    text,
                );
            }
            _ => {}
        }
    }
    entries
}

fn blocks(event: &Value) -> impl Iterator<Item = &Value> {
    event["message"]["content"].as_array().into_iter().flatten()
}

/// `Read src/lib.rs`, `Grep "fn main" in src`, `WebFetch https://…`, or the
/// tool name and its input.
fn tool_call(block: &Value) -> String {
    let name = str_of(&block["name"]);
    let input = &block["input"];
    let detail = match name.as_str() {
        "Read" => str_of(&input["file_path"]),
        "Grep" => {
            let path = input["path"].as_str().unwrap_or(".");
            format!("{:?} in {path}", str_of(&input["pattern"]))
        }
        "Glob" => str_of(&input["pattern"]),
        "WebFetch" => str_of(&input["url"]),
        "WebSearch" => format!("{:?}", str_of(&input["query"])),
        _ => input.to_string(),
    };
    format!("{name} {detail}")
}

fn tool_result_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        other => other.to_string(),
    }
}

fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

fn clip(text: &str) -> String {
    match text.char_indices().nth(MAX_TEXT) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_become_entries() {
        let log = [
            r#"5	{"type":"system","subtype":"init","model":"opus"}"#,
            r#"900	{"type":"assistant","message":{"content":[{"type":"text","text":"Reading the diff."},{"type":"tool_use","name":"Read","input":{"file_path":"src/lib.rs"}}]}}"#,
            r#"950	{"type":"user","message":{"content":[{"type":"tool_result","is_error":true,"content":"no such file"}]}}"#,
            r#"1200	{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Grep","input":{"pattern":"fn main","path":"src"}}]}}"#,
            r#"1300	{"type":"assistant","message":{"content":[{"type":"tool_use","name":"WebFetch","input":{"url":"https://docs.example.com/design","prompt":"Summarize"}}]}}"#,
            r#"1400	{"type":"assistant","message":{"content":[{"type":"tool_use","name":"WebSearch","input":{"query":"rate limit design"}}]}}"#,
            r#"60000	{"type":"result","subtype":"success","is_error":false,"duration_ms":59000,"num_turns":4,"total_cost_usd":0.123}"#,
            r#"60001	{"type":"resu"#,
        ]
        .join("\n");
        let entries = parse_log(&log);
        let shown: Vec<(u64, LogKind, &str)> = entries
            .iter()
            .map(|e| (e.elapsed_ms, e.kind.clone(), e.text.as_str()))
            .collect();
        assert_eq!(
            shown,
            vec![
                (5, LogKind::Info, "session started (opus)"),
                (900, LogKind::Text, "Reading the diff."),
                (900, LogKind::Tool, "Read src/lib.rs"),
                (950, LogKind::ToolError, "no such file"),
                (1200, LogKind::Tool, r#"Grep "fn main" in src"#),
                (
                    1300,
                    LogKind::Tool,
                    "WebFetch https://docs.example.com/design"
                ),
                (1400, LogKind::Tool, r#"WebSearch "rate limit design""#),
                (60000, LogKind::Done, "success in 59 s, 4 turns, $0.12"),
            ]
        );
    }

    #[test]
    fn long_text_is_clipped() {
        let text = "あ".repeat(MAX_TEXT + 5);
        assert_eq!(clip(&text).chars().count(), MAX_TEXT + 1);
    }
}
