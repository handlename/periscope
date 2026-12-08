//! A development-only MCP server for driving the app from an agent (ADR 15).
//! Built only with the `dev-mcp` feature in a debug build. It listens on
//! 127.0.0.1, answers JSON-RPC over HTTP POST (MCP's Streamable HTTP, JSON
//! responses only), and calls the same `AppState` methods as the UI.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, UNIX_EPOCH};

use base64::Engine;
use gpui::{App, Bounds, Entity, Pixels};
use periscope_core::pr::PrKey;
use periscope_core::settings::Locale;
use serde_json::{Value, json};

use crate::app_state::{AppState, ReviewDisplay};
use crate::ui::root::{CloseSettings, OpenSettings};

pub const DEFAULT_PORT: u16 = 47800;
/// Also checked by `packaging/bundle.sh`: a release binary must not contain it.
pub const SERVER_NAME: &str = "periscope-dev-mcp";

struct Call {
    request: Value,
    reply: mpsc::Sender<Reply>,
}

enum Reply {
    Json(Value),
    /// Window bounds in screen points; the HTTP thread takes the picture so the
    /// UI thread is not blocked while `screencapture` runs.
    Capture {
        id: Value,
        bounds: Bounds<Pixels>,
    },
}

/// Starts the server when `PERISCOPE_DEV_MCP` is set, on its value as a port
/// (any non-number uses the default port).
pub fn start(state: Entity<AppState>, cx: &mut App) {
    let Ok(port) = std::env::var("PERISCOPE_DEV_MCP") else {
        return;
    };
    let port = port.parse().unwrap_or(DEFAULT_PORT);
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("dev MCP server could not listen on 127.0.0.1:{port}: {e}");
            return;
        }
    };
    eprintln!("dev MCP server on http://127.0.0.1:{port}/mcp");
    let (tx, rx) = mpsc::channel::<Call>();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let tx = tx.clone();
            std::thread::spawn(move || {
                if let Err(e) = serve(stream, &tx) {
                    eprintln!("dev MCP connection: {e}");
                }
            });
        }
    });
    cx.spawn(async move |cx| {
        loop {
            while let Ok(call) = rx.try_recv() {
                let reply = cx.update(|cx| handle(&call.request, &state, cx));
                let _ = call.reply.send(reply);
            }
            cx.background_executor()
                .timer(Duration::from_millis(30))
                .await;
        }
    })
    .detach();
}

fn serve(stream: TcpStream, tx: &mpsc::Sender<Call>) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut out = stream;
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let mut length = 0;
    let mut foreign_origin = false;
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" {
            break;
        }
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.parse().unwrap_or(0),
            // Refuse pages in a browser (DNS rebinding); agents send no Origin.
            "origin" => {
                foreign_origin = !(value.starts_with("http://127.0.0.1")
                    || value.starts_with("http://localhost"))
            }
            _ => {}
        }
    }
    if foreign_origin {
        return respond(&mut out, "403 Forbidden", None);
    }
    if !request_line.starts_with("POST ") {
        return respond(&mut out, "405 Method Not Allowed", None);
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    let Ok(request) = serde_json::from_slice::<Value>(&body) else {
        let error = rpc_error(Value::Null, -32700, "parse error");
        return respond(&mut out, "400 Bad Request", Some(&error));
    };
    if request.get("id").is_none() {
        return respond(&mut out, "202 Accepted", None);
    }
    let (reply_tx, reply_rx) = mpsc::channel();
    let _ = tx.send(Call {
        request,
        reply: reply_tx,
    });
    let response = match reply_rx.recv_timeout(Duration::from_secs(30)) {
        Ok(Reply::Json(v)) => v,
        Ok(Reply::Capture { id, bounds }) => capture(id, bounds),
        Err(_) => rpc_error(Value::Null, -32603, "the app did not answer"),
    };
    respond(&mut out, "200 OK", Some(&response))
}

fn respond(out: &mut TcpStream, status: &str, body: Option<&Value>) -> std::io::Result<()> {
    let body = body.map(Value::to_string).unwrap_or_default();
    write!(
        out,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

fn capture(id: Value, bounds: Bounds<Pixels>) -> Value {
    std::thread::sleep(Duration::from_millis(300));
    let path = std::env::temp_dir().join(format!("periscope-dev-mcp-{}.png", std::process::id()));
    let region = format!(
        "{},{},{},{}",
        f32::from(bounds.origin.x),
        f32::from(bounds.origin.y),
        f32::from(bounds.size.width),
        f32::from(bounds.size.height)
    );
    let taken = std::process::Command::new("/usr/sbin/screencapture")
        .args(["-x", "-t", "png", "-R", &region])
        .arg(&path)
        .status();
    let png = match taken {
        Ok(s) if s.success() => std::fs::read(&path),
        Ok(s) => Err(std::io::Error::other(format!(
            "screencapture exited with {s}"
        ))),
        Err(e) => Err(e),
    };
    let _ = std::fs::remove_file(&path);
    match png {
        Ok(png) => tool_result(
            id,
            json!([{
                "type": "image",
                "mimeType": "image/png",
                "data": base64::engine::general_purpose::STANDARD.encode(png),
            }]),
            false,
        ),
        Err(e) => tool_text(id, format!("screenshot failed: {e}"), true),
    }
}

fn handle(request: &Value, state: &Entity<AppState>, cx: &mut App) -> Reply {
    let id = request["id"].clone();
    let result = match request["method"].as_str().unwrap_or_default() {
        "initialize" => json!({
            "protocolVersion": request["params"]["protocolVersion"]
                .as_str()
                .unwrap_or("2025-06-18"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
        }),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => {
            let name = request["params"]["name"].as_str().unwrap_or_default();
            let args = &request["params"]["arguments"];
            return match call_tool(name, args, state, cx) {
                Ok(ToolOutput::State) => {
                    Reply::Json(tool_text(id, snapshot(state.read(cx)).to_string(), false))
                }
                Ok(ToolOutput::Capture(bounds)) => Reply::Capture { id, bounds },
                Err(e) => Reply::Json(tool_text(id, e, true)),
            };
        }
        other => {
            return Reply::Json(rpc_error(id, -32601, &format!("unknown method {other}")));
        }
    };
    Reply::Json(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

enum ToolOutput {
    /// Answer with the state after the call.
    State,
    Capture(Bounds<Pixels>),
}

fn call_tool(
    name: &str,
    args: &Value,
    state: &Entity<AppState>,
    cx: &mut App,
) -> Result<ToolOutput, String> {
    let pr = || {
        args["pr"]
            .as_str()
            .and_then(parse_pr)
            .ok_or("`pr` must look like owner/repo#123")
    };
    match name {
        "get_state" => {}
        "refresh" => state.update(cx, |s, cx| s.refresh(cx)),
        "select_pr" => {
            let key = pr()?;
            state.update(cx, |s, cx| s.select(key, cx));
        }
        "start_review" => {
            let key = pr()?;
            state.update(cx, |s, cx| s.rereview(&key, cx));
        }
        "set_clone_path" => {
            let repo = args["repo"]
                .as_str()
                .ok_or("`repo` is required")?
                .to_string();
            let path = PathBuf::from(args["path"].as_str().ok_or("`path` is required")?);
            state.update(cx, |s, cx| s.set_clone_path(&repo, path, cx));
        }
        "update_settings" => {
            let mut settings = state.read(cx).settings.clone();
            if let Some(q) = args["query"].as_str() {
                settings.query = q.to_string();
            }
            if let Some(n) = args["max_auto_reviews"].as_u64() {
                settings.max_auto_reviews = n as usize;
            }
            if let Some(secs) = args["poll_interval_secs"].as_u64() {
                settings.set_poll_interval_secs(secs);
            }
            match args["locale"].as_str() {
                Some("en") => settings.locale = Locale::En,
                Some("ja") => settings.locale = Locale::Ja,
                Some(other) => return Err(format!("unknown locale {other}")),
                None => {}
            }
            state.update(cx, |s, cx| s.save_settings(settings, cx))?;
        }
        "open_settings" | "close_settings" => {
            let window = *cx.windows().first().ok_or("no window")?;
            window
                .update(cx, |_, window, cx| {
                    if name == "open_settings" {
                        window.dispatch_action(Box::new(OpenSettings), cx);
                    } else {
                        window.dispatch_action(Box::new(CloseSettings), cx);
                    }
                })
                .map_err(|e| e.to_string())?;
        }
        "screenshot" => {
            let window = *cx.windows().first().ok_or("no window")?;
            // The picture is of a screen region, so bring the window in front
            // of anything that overlaps it.
            cx.activate(true);
            let bounds = window
                .update(cx, |_, window, _| {
                    window.activate_window();
                    window.bounds()
                })
                .map_err(|e| e.to_string())?;
            return Ok(ToolOutput::Capture(bounds));
        }
        other => return Err(format!("unknown tool {other}")),
    }
    Ok(ToolOutput::State)
}

fn tools() -> Value {
    let pr = json!({
        "type": "object",
        "properties": { "pr": { "type": "string", "description": "owner/repo#123" } },
        "required": ["pr"],
    });
    let none = json!({ "type": "object", "properties": {} });
    json!([
        { "name": "get_state", "inputSchema": none,
          "description": "Settings (no token), poll state, errors, the selected PR and every listed PR with its review state." },
        { "name": "refresh", "inputSchema": none,
          "description": "Refresh the PR list now, like ⇧⌘R. Returns the state right after; poll get_state for the result." },
        { "name": "select_pr", "inputSchema": pr, "description": "Select a PR in the list." },
        { "name": "start_review", "inputSchema": pr,
          "description": "Start a first-pass review or a re-review, like the Review button. This runs Claude Code and costs tokens." },
        { "name": "set_clone_path",
          "inputSchema": {
              "type": "object",
              "properties": {
                  "repo": { "type": "string", "description": "owner/repo" },
                  "path": { "type": "string", "description": "absolute path of a clone of repo" },
              },
              "required": ["repo", "path"],
          },
          "description": "Set a repository's clone path, as after picking a folder in Finder." },
        { "name": "update_settings",
          "inputSchema": {
              "type": "object",
              "properties": {
                  "query": { "type": "string" },
                  "max_auto_reviews": { "type": "integer", "minimum": 0 },
                  "poll_interval_secs": { "type": "integer", "minimum": 60 },
                  "locale": { "type": "string", "enum": ["en", "ja"] },
              },
          },
          "description": "Change settings and save them, as the Save button does. The token cannot be set here." },
        { "name": "open_settings", "inputSchema": none, "description": "Open the settings view." },
        { "name": "close_settings", "inputSchema": none, "description": "Close the settings view." },
        { "name": "screenshot", "inputSchema": none,
          "description": "A PNG of the window. Brings the app to the front first. Needs Screen Recording permission for the process that launched the app." },
    ])
}

fn snapshot(s: &AppState) -> Value {
    let settings = &s.settings;
    let prs: Vec<Value> = s
        .prs
        .iter()
        .map(|pr| {
            let review = match s.review_display(&pr.key) {
                None if s.is_unconfigured(&pr.key) => "clone path not set".to_string(),
                None => "not reviewed".to_string(),
                Some(ReviewDisplay::Waiting) => "waiting".to_string(),
                Some(ReviewDisplay::Running) => "running".to_string(),
                Some(ReviewDisplay::Failed(reason)) => format!("failed: {reason}"),
                Some(ReviewDisplay::Interrupted) => "interrupted".to_string(),
                Some(ReviewDisplay::Done) => "done".to_string(),
            };
            json!({
                "pr": pr.key.to_string(),
                "title": pr.title,
                "author": pr.author,
                "updated_at": pr.updated_at,
                "head_sha": pr.head_sha,
                "review": review,
                "has_note": s.records.get(&pr.key).is_some_and(|r| r.note.is_some()),
            })
        })
        .collect();
    json!({
        "settings": {
            "query": settings.query,
            "poll_interval_secs": settings.poll_interval_secs(),
            "max_auto_reviews": settings.max_auto_reviews,
            "locale": settings.locale.code(),
            "repos": settings.repos.iter().map(|r| json!({
                "repo": r.repo,
                "clone_path": r.clone_path,
            })).collect::<Vec<_>>(),
        },
        "has_pat": s.has_pat,
        "polling": s.polling,
        "last_polled": s.last_polled
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs()),
        "poll_error": s.poll_error,
        "save_error": s.save_error,
        "clone_error": s.clone_error,
        "selected": s.selected.as_ref().map(PrKey::to_string),
        "prs": prs,
    })
}

fn parse_pr(text: &str) -> Option<PrKey> {
    let (repo, number) = text.split_once('#')?;
    let (owner, name) = repo.split_once('/')?;
    Some(PrKey::new(owner, name, number.parse().ok()?))
}

fn tool_text(id: Value, text: String, is_error: bool) -> Value {
    tool_result(id, json!([{ "type": "text", "text": text }]), is_error)
}

fn tool_result(id: Value, content: Value, is_error: bool) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": { "content": content, "isError": is_error },
    })
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pr_keys_parse() {
        assert_eq!(parse_pr("acme/app#7"), Some(PrKey::new("acme", "app", 7)));
        assert_eq!(parse_pr("acme/app"), None);
        assert_eq!(parse_pr("app#7"), None);
    }

    #[test]
    fn every_tool_has_a_schema() {
        for tool in tools().as_array().unwrap() {
            assert!(tool["name"].is_string());
            assert_eq!(tool["inputSchema"]["type"], "object");
        }
    }
}
