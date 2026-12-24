//! Uses command line tools the user has installed and signed in to themselves: Claude Code (Claude
//! plan) and Codex (ChatGPT plan).
//!
//! Onda never sees or stores a login. It starts the unmodified program, hands it text and reads the
//! answer. Every built-in tool of the assistant is switched off, so a dictated sentence can never
//! turn into an action on the computer.

use crate::llm::ChatRequest;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A started CLI that waits for its message. Starting takes over a second, so it happens while the
/// user is still speaking.
struct WarmClaude {
    model: String,
    system: String,
    started: Instant,
    process: Process,
}

static WARM: Mutex<Option<WarmClaude>> = Mutex::new(None);

struct Process {
    // Killed on drop.
    _child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Process {
    async fn send(&mut self, message: &Value) -> Result<(), String> {
        let line = format!("{message}\n");
        self.stdin
            .write_all(line.as_bytes())
            .await
            .map_err(|_| "Das Programm hat sich beendet.".to_string())?;
        self.stdin.flush().await.map_err(|e| e.to_string())
    }

    /// Next JSON line, skipping anything else the program prints.
    async fn next(&mut self) -> Result<Value, String> {
        while let Some(line) = self.lines.next_line().await.map_err(|e| e.to_string())? {
            if let Ok(v) = serde_json::from_str(&line) {
                return Ok(v);
            }
        }
        Err("Das Programm hat sich ohne Antwort beendet.".to_string())
    }
}

/// Finds a program the way a terminal would, including npm's `.cmd` launchers on Windows.
pub fn find_cli(name: &str) -> Option<PathBuf> {
    let names: Vec<String> = if cfg!(target_os = "windows") {
        vec![format!("{name}.exe"), format!("{name}.cmd")]
    } else {
        vec![name.to_string()]
    };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    // Apps started from the desktop often do not get the PATH of the terminal.
    if let Some(home) = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }) {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".claude").join("local"));
    }
    if cfg!(target_os = "macos") {
        dirs.push("/opt/homebrew/bin".into());
        dirs.push("/usr/local/bin".into());
    }
    if let Some(roaming) = std::env::var_os("APPDATA") {
        dirs.push(PathBuf::from(roaming).join("npm"));
    }
    dirs.iter()
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

fn spawn(program: &Path, args: &[&str]) -> Result<Process, String> {
    // An empty folder, so the assistant finds no project files or instructions to pick up.
    let cwd = std::env::temp_dir().join("onda-cli");
    std::fs::create_dir_all(&cwd).map_err(|e| e.to_string())?;

    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(&cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    // Leftovers of a surrounding Claude Code session would change how the CLI behaves, and an API
    // key in the environment would silently bill the API instead of using the plan.
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy();
        let config_dir = name == "CLAUDE_CONFIG_DIR";
        if (name.starts_with("CLAUDE") && !config_dir) || name.starts_with("ANTHROPIC_") {
            cmd.env_remove(&key);
        }
    }
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Programm lässt sich nicht starten: {e}"))?;
    let stdin = child.stdin.take().ok_or("stdin fehlt")?;
    let stdout = child.stdout.take().ok_or("stdout fehlt")?;
    Ok(Process {
        _child: child,
        stdin,
        lines: BufReader::new(stdout).lines(),
    })
}

fn spawn_claude(model: &str, system: &str) -> Result<Process, String> {
    let program = find_cli("claude")
        .ok_or("Claude Code ist nicht installiert (claude.ai/code).".to_string())?;
    let model = if model.trim().is_empty() { "haiku" } else { model.trim() };
    // The prompt goes through a file: launcher scripts on Windows cannot pass on line breaks.
    let dir = std::env::temp_dir().join("onda-cli-prompts");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // The prompt holds the user's glossary, so old files are not left lying around.
    for old in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let age = old.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if age.is_some_and(|a| a > Duration::from_secs(300)) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    let file = dir.join(format!("{:016x}.txt", fingerprint(system)));
    std::fs::write(&file, system).map_err(|e| e.to_string())?;
    let file = file.to_string_lossy();
    spawn(
        &program,
        &[
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--model",
            model,
            "--effort",
            "low",
            "--tools",
            "",
            "--system-prompt-file",
            &file,
            "--no-session-persistence",
            "--setting-sources",
            "",
            "--strict-mcp-config",
            "--disable-slash-commands",
        ],
    )
}

fn fingerprint(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// Starts Claude Code ahead of time for a request with exactly this model and prompt.
pub fn prewarm_claude(model: &str, system: &str) {
    let mut slot = WARM.lock().unwrap();
    let usable = slot.as_ref().is_some_and(|w| {
        w.model == model && w.system == system && w.started.elapsed() < Duration::from_secs(240)
    });
    if !usable {
        *slot = spawn_claude(model, system).ok().map(|process| WarmClaude {
            model: model.to_string(),
            system: system.to_string(),
            started: Instant::now(),
            process,
        });
    }
}

pub async fn claude(model: &str, req: &ChatRequest<'_>) -> Result<String, String> {
    let warm = WARM
        .lock()
        .unwrap()
        .take()
        .filter(|w| w.model == model && w.system == req.system);
    let mut process = match warm {
        Some(w) => w.process,
        None => spawn_claude(model, req.system)?,
    };
    let work = async {
        process
            .send(&json!({
                "type": "user",
                "message": { "role": "user", "content": req.user }
            }))
            .await?;
        loop {
            let event = process.next().await?;
            if event["type"] == "result" {
                let text = event["result"].as_str().unwrap_or_default().to_string();
                return if event["is_error"] == true || event["subtype"] != "success" {
                    Err(claude_error(&text))
                } else {
                    Ok(text)
                };
            }
        }
    };
    // Starting the program alone can take longer than a dictation is allowed to wait.
    tokio::time::timeout(req.timeout.max(Duration::from_secs(12)), work)
        .await
        .map_err(|_| "Claude hat nicht rechtzeitig geantwortet.".to_string())?
}

fn claude_error(text: &str) -> String {
    let lower = text.to_lowercase();
    if lower.contains("login") || lower.contains("api key") || lower.contains("authenticat") {
        "Claude Code ist nicht angemeldet. Öffne ein Terminal, starte `claude` und melde dich an."
            .to_string()
    } else if lower.contains("limit") {
        "Das Nutzungslimit deines Claude-Abos ist erreicht.".to_string()
    } else {
        format!("Claude: {}", text.chars().take(160).collect::<String>())
    }
}

pub async fn codex(model: &str, req: &ChatRequest<'_>) -> Result<String, String> {
    let program = find_cli("codex").ok_or("Codex ist nicht installiert.".to_string())?;
    // The user's own MCP servers are of no use here and only slow down the start.
    let mut p = spawn(&program, &["app-server", "-c", "mcp_servers={}"])?;
    let work = async {
        p.send(&json!({ "id": 0, "method": "initialize", "params": {
            "clientInfo": { "name": "onda", "title": "Onda", "version": env!("CARGO_PKG_VERSION") }
        }}))
        .await?;
        codex_result(&mut p, 0).await?;
        p.send(&json!({ "method": "initialized" })).await?;

        let mut start = json!({
            "ephemeral": true,
            "baseInstructions": req.system,
            "sandbox": "read-only",
            "approvalPolicy": "never",
            "cwd": std::env::temp_dir().join("onda-cli").to_string_lossy()
        });
        if !model.trim().is_empty() {
            start["model"] = json!(model.trim());
        }
        p.send(&json!({ "id": 1, "method": "thread/start", "params": start }))
            .await?;
        let thread = codex_result(&mut p, 1).await?;
        let thread_id = thread["thread"]["id"].clone();
        p.send(&json!({ "id": 2, "method": "turn/start", "params": {
            "threadId": thread_id,
            "effort": "low",
            "input": [{ "type": "text", "text": req.user }]
        }}))
        .await?;

        let mut answer = String::new();
        loop {
            let event = p.next().await?;
            if event["id"] == 2 && event.get("error").is_some() {
                return Err(codex_error(&event["error"]));
            }
            match event["method"].as_str() {
                Some("item/completed") if event["params"]["item"]["type"] == "agentMessage" => {
                    answer = event["params"]["item"]["text"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string();
                }
                Some("turn/completed") => {
                    let turn = &event["params"]["turn"];
                    return if turn["status"] == "completed" {
                        Ok(answer)
                    } else {
                        Err(codex_error(&turn["error"]))
                    };
                }
                // A rejected login is retried for a long time; no need to wait for that.
                Some("error") if event.to_string().contains("401") => {
                    return Err(codex_error(&event["params"]["error"]));
                }
                _ => {}
            }
        }
    };
    tokio::time::timeout(req.timeout.max(Duration::from_secs(20)), work)
        .await
        .map_err(|_| "ChatGPT hat nicht rechtzeitig geantwortet.".to_string())?
}

async fn codex_result(p: &mut Process, id: u64) -> Result<Value, String> {
    loop {
        let event = p.next().await?;
        if event["id"] == id {
            return match event.get("error") {
                Some(e) => Err(codex_error(e)),
                None => Ok(event["result"].clone()),
            };
        }
    }
}

fn codex_error(error: &Value) -> String {
    let text = error.to_string();
    if text.contains("401") || text.to_lowercase().contains("unauthorized") {
        return "Codex ist nicht mehr angemeldet. Führe im Terminal `codex login` aus.".to_string();
    }
    let message = error["message"].as_str().unwrap_or("unbekannter Fehler");
    format!("ChatGPT: {}", message.chars().take(160).collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_problems_are_explained() {
        // Error object as sent by codex-cli 0.162.1 on 2026-12-23.
        let e = json!({ "message": "workspace routing discovery unauthorized (401)",
                        "codexErrorInfo": "other" });
        assert!(codex_error(&e).contains("codex login"));
        assert!(claude_error("Invalid API key · Please run /login").contains("nicht angemeldet"));
        assert!(claude_error("You've hit your weekly limit").contains("Nutzungslimit"));
    }

    /// Costs a little of the plan's allowance, so it only runs on request:
    /// `cargo test claude_plan -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn claude_plan_cleans_up_a_sentence() {
        let system = "Remove hesitation sounds from the text. Output only the text.";
        prewarm_claude("haiku", system);
        tokio::time::sleep(Duration::from_secs(4)).await;
        let started = Instant::now();
        let answer = claude(
            "haiku",
            &ChatRequest {
                system,
                user: "ähm wir treffen uns äh morgen um zehn",
                max_tokens: 100,
                timeout: Duration::from_secs(20),
            },
        )
        .await
        .unwrap();
        println!("{} ms: {answer}", started.elapsed().as_millis());
        assert!(answer.contains("morgen") && !answer.contains("äh"));
    }

    /// `cargo test codex_plan -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn codex_plan_cleans_up_a_sentence() {
        let answer = codex(
            "",
            &ChatRequest {
                system: "Remove hesitation sounds from the text. Output only the text.",
                user: "ähm wir treffen uns äh morgen um zehn",
                max_tokens: 100,
                timeout: Duration::from_secs(40),
            },
        )
        .await;
        println!("{answer:?}");
        assert!(answer.unwrap().contains("morgen"));
    }
}
