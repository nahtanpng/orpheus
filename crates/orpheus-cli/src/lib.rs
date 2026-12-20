//! The `orpheus` CLI, used by the hooks and by bots from inside an agent.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use orpheus_core::WorkerRequest;
use orpheus_core::agent::Outcome;
use orpheus_core::ai_info::Homes;
use orpheus_core::launch::PERMISSION_TIMEOUT_SECS;
use orpheus_core::messages::{MessageKind, SendRequest};
use orpheus_core::status_line;
use serde_json::{Value, json};

#[derive(Parser)]
#[command(name = "orpheus", about = "Talks to Orpheus from inside an agent")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Forwards an agent hook (internal use).
    Hook {
        source: String,
        /// Codex sends the JSON as an argument; Claude, through stdin.
        payload: Option<String>,
    },
    /// Claude's status line: tells the plan limits, then draws the user's (internal use).
    #[command(hide = true)]
    Statusline,
    /// Reports the project's setup (internal use).
    #[command(hide = true)]
    SetupStatus { code: Option<u32> },
    /// Sends a message to another agent or bot.
    Send {
        /// bot:<name> or agent:<id>
        #[arg(long, default_value = "")]
        to: String,
        /// question, reply, handoff or note
        #[arg(long = "type", default_value = "note")]
        kind: MessageKind,
        #[arg(long, default_value = "")]
        subject: String,
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
        /// On a handoff, creates a worktree with this branch.
        #[arg(long)]
        worktree: Option<String>,
    },
    /// Starts and follows worker agents.
    Worker {
        #[command(subcommand)]
        command: WorkerCommand,
    },
    /// Lists the agents.
    Ls {
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
enum WorkerCommand {
    /// Starts a worker on a task.
    Start {
        #[arg(long, conflicts_with = "spec_file")]
        spec: Option<String>,
        #[arg(long)]
        spec_file: Option<PathBuf>,
        /// claude, codex, opencode, antigravity or bot:<name>
        #[arg(long)]
        agent: Option<String>,
        #[arg(long, default_value = "current")]
        worktree: Place,
        /// Branch of the new worktree.
        #[arg(long)]
        name: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        effort: Option<String>,
    },
    /// Reports the end of your own task to your coordinator.
    Done {
        #[arg(long)]
        outcome: Outcome,
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
    },
    /// Lists your workers.
    Ls,
    /// Shows a worker's last message, and with `--limit` the end of its terminal.
    Read {
        id: String,
        #[arg(long, default_value_t = 0)]
        limit: usize,
    },
    /// Lists the files a worker changed, with `--full` or `--path` the patch.
    Diff {
        id: String,
        /// The whole patch, up to 40 KB.
        #[arg(long)]
        full: bool,
        /// Only the patch of this file or folder; can be repeated.
        #[arg(long = "path")]
        paths: Vec<String>,
    },
    /// Gives a worker more work, a correction or an answer.
    Send {
        id: String,
        #[arg(long, conflicts_with = "body_file")]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<PathBuf>,
    },
    /// Stops a worker.
    Stop { id: String },
}

#[derive(Clone, Copy, ValueEnum)]
enum Place {
    /// Your own folder.
    Current,
    /// A branch of its own, from yours.
    New,
}

/// A text given inline or in a file.
fn text(inline: Option<String>, file: Option<PathBuf>, flag: &str) -> Result<String> {
    match (inline, file) {
        (Some(t), _) => Ok(t),
        (None, Some(f)) => {
            std::fs::read_to_string(&f).with_context(|| format!("reading {}", f.display()))
        }
        (None, None) => bail!("pass --{flag} or --{flag}-file"),
    }
}

fn request(command: WorkerCommand) -> Result<WorkerRequest> {
    Ok(match command {
        WorkerCommand::Start {
            spec,
            spec_file,
            agent,
            worktree,
            name,
            model,
            effort,
        } => WorkerRequest::Start {
            spec: text(spec, spec_file, "spec")?,
            agent,
            new_worktree: matches!(worktree, Place::New),
            name,
            model,
            effort,
        },
        WorkerCommand::Done {
            outcome,
            body,
            body_file,
        } => WorkerRequest::Done {
            outcome,
            body: text(body, body_file, "body")?,
        },
        WorkerCommand::Ls => WorkerRequest::Ls,
        WorkerCommand::Read { id, limit } => WorkerRequest::Read { id, lines: limit },
        WorkerCommand::Diff { id, full, paths } => WorkerRequest::Diff { id, full, paths },
        WorkerCommand::Send {
            id,
            body,
            body_file,
        } => WorkerRequest::Send {
            id,
            body: text(body, body_file, "body")?,
        },
        WorkerCommand::Stop { id } => WorkerRequest::Stop { id },
    })
}

pub fn run(args: Vec<OsString>) -> i32 {
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let _ = e.print();
            return e.exit_code();
        }
    };
    match cli.command {
        // A hook must never get in the agent's way: no output and always success.
        Command::Hook { source, payload } => {
            if let Err(e) = hook(&source, payload) {
                eprintln!("orpheus hook: {e:#}");
            }
            0
        }
        Command::Statusline => statusline().unwrap_or_else(|e| {
            eprintln!("orpheus statusline: {e:#}");
            1
        }),
        command => match execute(command) {
            Ok(()) => 0,
            Err(e) => {
                eprintln!("orpheus: {e:#}");
                1
            }
        },
    }
}

fn execute(command: Command) -> Result<()> {
    match command {
        Command::Send {
            to,
            kind,
            subject,
            body,
            body_file,
            worktree,
        } => {
            let body = text(body, body_file, "body")?;
            let request = SendRequest {
                to,
                kind,
                subject,
                body,
                worktree,
            };
            let sent = call("/send", Some(serde_json::to_value(request)?))?;
            println!(
                "sent to {} (agent:{})",
                sent["to_name"].as_str().unwrap_or("?"),
                sent["to_agent"].as_str().unwrap_or("?")
            );
        }
        Command::Worker { command } => {
            let body = serde_json::to_value(request(command)?)?;
            // Creating a worktree can take a while.
            let answer = call_within("/worker", Some(body), Duration::from_secs(60))?;
            println!("{}", answer["text"].as_str().unwrap_or_default());
        }
        Command::Ls { json } => {
            let agents = call("/agents", None)?;
            if json {
                println!("{agents:#}");
                return Ok(());
            }
            for a in agents.as_array().into_iter().flatten() {
                let text = |k: &str| a[k].as_str().unwrap_or("-").to_string();
                println!(
                    "agent:{}  {:<10} {:<10} {}",
                    text("id"),
                    text("state"),
                    a["bot"]
                        .as_str()
                        .unwrap_or_else(|| a["kind"].as_str().unwrap_or("-")),
                    text("title")
                );
            }
        }
        Command::SetupStatus { code } => {
            call("/setup", Some(json!({ "code": code })))?;
        }
        Command::Hook { .. } | Command::Statusline => unreachable!("handled in run"),
    }
    Ok(())
}

/// Set for the user's status line, so that one calling this one doesn't loop.
const IN_STATUS_LINE: &str = "ORPHEUS_STATUSLINE";

/// Runs the user's status line on the same input, printing what it prints, and
/// sends Orpheus the plan limits and how full the context is. Returns the exit code.
fn statusline() -> Result<i32> {
    let mut input = Vec::new();
    std::io::stdin().take(1024 * 1024).read_to_end(&mut input)?;
    let session: Value = serde_json::from_slice(&input).unwrap_or_default();
    let project = session["workspace"]["project_dir"]
        .as_str()
        .or_else(|| session["cwd"].as_str())
        .unwrap_or(".");
    let theirs = status_line::of_user(&Homes::from_env().claude, Path::new(project))
        .filter(|_| std::env::var_os(IN_STATUS_LINE).is_none());
    let child = theirs
        .map(|line| {
            let mut child =
                orpheus_core::platform::command(orpheus_core::platform::shell_program())
                    .arg("-c")
                    .arg(line["command"].as_str().unwrap_or_default())
                    .env(IN_STATUS_LINE, "1")
                    .stdin(Stdio::piped())
                    .spawn()
                    .context("running your status line")?;
            // It may well not read its input.
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(&input);
            }
            anyhow::Ok(child)
        })
        .transpose()?;
    let limits = &session["rate_limits"];
    if limits.is_object() && std::env::var_os("ORPHEUS_HOOK_URL").is_some() {
        let wait = Duration::from_secs(1);
        if let Err(e) = call_within("/limits", Some(limits.clone()), wait) {
            eprintln!("orpheus statusline: {e:#}");
        }
    }
    let context = &session["context_window"];
    if context["used_percentage"].is_number() && std::env::var_os("ORPHEUS_HOOK_URL").is_some() {
        let wait = Duration::from_secs(1);
        if let Err(e) = call_within("/context", Some(context.clone()), wait) {
            eprintln!("orpheus statusline: {e:#}");
        }
    }
    Ok(match child {
        Some(mut child) => child.wait()?.code().unwrap_or(1),
        None => 0,
    })
}

/// Hook fields may carry whole files; only what is needed goes on.
fn trim_hook(source: &str, raw: &str) -> Result<Value> {
    let v: Value = serde_json::from_str(raw)?;
    let cut = |v: &Value| v.as_str().map(|s| s.chars().take(500).collect::<String>());
    // Codex sends two shapes: hooks, like Claude's, and the older `notify`.
    Ok(if source == "codex" && !v["hook_event_name"].is_string() {
        json!({
            "hook_event_name": v["type"],
            "session_id": v["thread-id"],
            "last_assistant_message": cut(&v["last-assistant-message"]),
        })
    } else {
        json!({
            "hook_event_name": v["hook_event_name"],
            "tool_name": v["tool_name"],
            "tool_input": if v["tool_input"].to_string().len() < 512 * 1024 { v["tool_input"].clone() } else { Value::Null },
            "notification_type": v["notification_type"],
            "session_id": v["session_id"],
            "transcript_path": v["transcript_path"],
            "message": cut(&v["message"]),
            "prompt": cut(&v["prompt"]),
            "last_assistant_message": cut(&v["last_assistant_message"]),
        })
    })
}

fn hook(source: &str, payload: Option<String>) -> Result<()> {
    // Outside Orpheus (a regular Codex session, for example) there is nothing to do.
    if std::env::var_os("ORPHEUS_HOOK_URL").is_none() {
        return Ok(());
    }
    let raw = match payload {
        Some(p) => p,
        None => {
            let mut s = String::new();
            std::io::stdin()
                .take(16 * 1024 * 1024)
                .read_to_string(&mut s)?;
            s
        }
    };
    if source == "antigravity" {
        return hook_antigravity(&raw);
    }
    let mut event = trim_hook(source, &raw)?;
    if source == "opencode" && event["hook_event_name"] == "QuestionRequest" {
        if let Some(normalized) = antigravity_question(&event["tool_input"]) {
            let request = json!({
                "hook_event_name": "PermissionRequest",
                "session_id": event["session_id"],
                "transcript_path": event["transcript_path"],
                "tool_name": "AskUserQuestion",
                "tool_input": normalized,
            });
            let wait = Duration::from_secs(PERMISSION_TIMEOUT_SECS - 10);
            let decision = call_within("/ask", Some(request), wait)?;
            let answer = decision["hookSpecificOutput"]["decision"]["updatedInput"]["answers"]
                .as_object()
                .and_then(|m| m.values().next())
                .and_then(|v| v.as_str())
                .or_else(|| {
                    (decision["hookSpecificOutput"]["decision"]["behavior"] == "deny")
                        .then_some(decision["hookSpecificOutput"]["decision"]["message"].as_str())
                        .flatten()
                });
            if let Some(answer) = answer {
                println!("{}", json!({ "answer": answer }));
            }
        }
        return Ok(());
    }
    if source == "opencode" && event["hook_event_name"] == "PermissionRequest" {
        let tool = event["tool_name"].as_str().unwrap_or_default().to_string();
        let resources = event["tool_input"]["resources"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let first = resources
            .first()
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if matches!(tool.as_str(), "shell" | "bash") {
            event["tool_name"] = json!("Bash");
            event["tool_input"] = json!({ "command": first });
        } else if !first.is_empty() && matches!(tool.as_str(), "edit" | "write" | "read") {
            event["tool_input"]["path"] = json!(first);
        }
    }
    if event["hook_event_name"] == "PermissionRequest" {
        // The only output a hook produces here: the user's decision.
        let wait = Duration::from_secs(PERMISSION_TIMEOUT_SECS - 10);
        let decision = call_within("/ask", Some(event), wait)?;
        if source == "opencode" {
            if let Some(out) = opencode_decision(&decision) {
                println!("{out}");
            }
        } else if decision.get("hookSpecificOutput").is_some() {
            println!("{decision}");
        }
    } else {
        call("/hook", Some(event))?;
    }
    Ok(())
}

fn opencode_decision(claude: &Value) -> Option<Value> {
    let decision = &claude["hookSpecificOutput"]["decision"];
    match decision["behavior"].as_str()? {
        "allow" => Some(json!({ "decision": "allow" })),
        "deny" => Some(json!({
            "decision": "deny",
            "reason": decision["message"].as_str().unwrap_or("The user denied it."),
        })),
        _ => None,
    }
}

fn antigravity_needs_approval(tool: &str) -> bool {
    matches!(
        tool,
        "run_command"
            | "write_file"
            | "edit_file"
            | "replace_file_content"
            | "write_to_file"
            | "delete_file"
            | "move_file"
            | "create_file"
            | "apply_patch"
    ) || tool.contains("command")
        || tool.contains("write")
        || tool.contains("edit")
        || tool.contains("delete")
        || tool.contains("patch")
}

fn antigravity_input(tool: &str, input: &Value) -> Value {
    if tool == "run_command"
        && let Some(command) = input["CommandLine"].as_str()
    {
        return json!({
            "command": command,
            "description": input["toolSummary"].as_str().unwrap_or_default(),
        });
    }
    input.clone()
}

fn hook_path(value: &Value) -> Option<String> {
    let path = value.as_str()?;
    if let Some(rest) = path.strip_prefix("~/") {
        let home = std::env::var("HOME").ok()?;
        return Some(format!("{home}/{rest}"));
    }
    Some(path.to_string())
}

fn antigravity_question(input: &Value) -> Option<Value> {
    let questions = input["questions"].as_array()?;
    let [q] = questions.as_slice() else {
        return None;
    };
    if q["is_multi_select"].as_bool() == Some(true) || q["multiSelect"].as_bool() == Some(true) {
        return None;
    }
    let options: Vec<Value> = q["options"]
        .as_array()?
        .iter()
        .filter_map(|option| {
            option
                .as_str()
                .map(|label| json!({ "label": label }))
                .or_else(|| {
                    option["label"]
                        .as_str()
                        .map(|label| json!({ "label": label }))
                })
        })
        .collect();
    if options.is_empty() {
        return None;
    }
    Some(json!({
        "questions": [{
            "question": q["question"].as_str()?,
            "multiSelect": false,
            "options": options,
        }]
    }))
}

fn hook_antigravity(raw: &str) -> Result<()> {
    let v: Value = serde_json::from_str(raw)?;
    let name = v["hookEventName"].as_str().unwrap_or_default();
    let session_id = v["conversationId"].as_str();
    let transcript = hook_path(&v["transcriptPath"]);
    let transcript_path = transcript.as_deref();
    let tool = v["toolCall"]["name"].as_str().unwrap_or("tool");
    let input = &v["toolCall"]["args"];
    match name {
        "SessionStart" => {
            call(
                "/hook",
                Some(json!({
                    "hook_event_name": "SessionStart",
                    "session_id": session_id,
                    "transcript_path": transcript_path,
                })),
            )?;
            let guide = std::env::var("ORPHEUS_GUIDE_FILE")
                .ok()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .filter(|s| !s.trim().is_empty());
            if let Some(guide) = guide {
                println!(
                    "{}",
                    json!({
                        "injectSteps": [{ "systemMessage": { "systemMessage": guide } }]
                    })
                );
            } else {
                println!("{{}}");
            }
        }
        "PreInvocation" => {
            call(
                "/hook",
                Some(json!({
                    "hook_event_name": "UserPromptSubmit",
                    "session_id": session_id,
                    "transcript_path": transcript_path,
                    "prompt": v["lastUserInput"],
                })),
            )?;
            println!("{{}}");
        }
        "PreToolUse" => {
            if tool == "ask_question" {
                let normalized = antigravity_question(input);
                if let Some(normalized) = normalized {
                    let event = json!({
                        "hook_event_name": "PermissionRequest",
                        "session_id": session_id,
                        "transcript_path": transcript_path,
                        "tool_name": "AskUserQuestion",
                        "tool_input": normalized,
                    });
                    let wait = Duration::from_secs(PERMISSION_TIMEOUT_SECS - 10);
                    let decision = call_within("/ask", Some(event), wait)?;
                    let answer =
                        decision["hookSpecificOutput"]["decision"]["updatedInput"]["answers"]
                            .as_object()
                            .and_then(|m| m.values().next())
                            .and_then(|v| v.as_str());
                    if let Some(answer) = answer {
                        println!(
                            "{}",
                            json!({
                                "decision": "deny",
                                "reason": format!("The user answered: {answer}"),
                            })
                        );
                    } else if decision["hookSpecificOutput"]["decision"]["behavior"] == "deny" {
                        println!(
                            "{}",
                            json!({
                                "decision": "deny",
                                "reason": decision["hookSpecificOutput"]["decision"]["message"]
                                    .as_str()
                                    .unwrap_or("The user denied it."),
                            })
                        );
                    } else {
                        println!("{{}}");
                    }
                } else {
                    println!("{{}}");
                }
            } else if antigravity_needs_approval(tool) {
                let event = json!({
                    "hook_event_name": "PermissionRequest",
                    "session_id": session_id,
                    "transcript_path": transcript_path,
                    "tool_name": tool,
                    "tool_input": antigravity_input(tool, input),
                });
                let wait = Duration::from_secs(PERMISSION_TIMEOUT_SECS - 10);
                let decision = call_within("/ask", Some(event), wait)?;
                let d = &decision["hookSpecificOutput"]["decision"];
                if d["behavior"] == "allow" {
                    println!("{}", json!({ "decision": "auto_approve" }));
                } else if d["behavior"] == "deny" {
                    println!(
                        "{}",
                        json!({
                            "decision": "deny",
                            "reason": d["message"].as_str().unwrap_or("The user denied it."),
                        })
                    );
                } else {
                    println!("{{}}");
                }
            } else {
                call(
                    "/hook",
                    Some(json!({
                        "hook_event_name": "PreToolUse",
                        "session_id": session_id,
                        "transcript_path": transcript_path,
                        "tool_name": tool,
                        "tool_input": input,
                    })),
                )?;
                println!("{{}}");
            }
        }
        "PostToolUse" => {
            call(
                "/hook",
                Some(json!({
                    "hook_event_name": "PostToolUse",
                    "session_id": session_id,
                    "transcript_path": transcript_path,
                    "tool_name": tool,
                    "tool_input": input,
                })),
            )?;
            println!("{{}}");
        }
        "Stop" => {
            call(
                "/hook",
                Some(json!({
                    "hook_event_name": "Stop",
                    "session_id": session_id,
                    "transcript_path": transcript_path,
                    "last_assistant_message": v["lastAssistantMessage"],
                })),
            )?;
            println!("{}", json!({ "decision": "stop" }));
        }
        "PostInvocation" => {
            println!("{{}}");
        }
        _ => {
            println!("{{}}");
        }
    }
    Ok(())
}

fn call(path: &str, body: Option<Value>) -> Result<Value> {
    call_within(path, body, Duration::from_secs(4))
}

fn call_within(path: &str, body: Option<Value>, wait: Duration) -> Result<Value> {
    let url = std::env::var("ORPHEUS_HOOK_URL")
        .context("this command only works inside an Orpheus agent")?;
    let auth = format!("Bearer {}", std::env::var("ORPHEUS_TOKEN")?);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(wait))
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into();
    let full = format!("{url}{path}");
    let mut response = match body {
        Some(b) => agent
            .post(&full)
            .header("Authorization", &auth)
            .send(b.to_string())?,
        None => agent.get(&full).header("Authorization", &auth).call()?,
    };
    let ok = response.status().is_success();
    let value: Value = serde_json::from_str(&response.body_mut().read_to_string()?)?;
    if !ok {
        bail!(
            "{}",
            value["error"]
                .as_str()
                .unwrap_or("Orpheus refused the request")
        );
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_commands_become_requests() {
        let parse = |line: &str| {
            let cli = Cli::try_parse_from(line.split(' ')).ok()?;
            let Command::Worker { command } = cli.command else {
                return None;
            };
            request(command).ok()
        };
        let start = parse("orpheus worker start --spec x --worktree new --name b");
        assert!(matches!(
            start,
            Some(WorkerRequest::Start { new_worktree: true, ref name, .. }) if name.as_deref() == Some("b")
        ));
        assert!(matches!(
            parse("orpheus worker done --outcome failed --body no"),
            Some(WorkerRequest::Done {
                outcome: Outcome::Failed,
                ..
            })
        ));
        assert!(parse("orpheus worker done --outcome maybe --body x").is_none());
        assert!(parse("orpheus worker start").is_none());
    }

    #[test]
    fn hooks_keep_the_transcript_path() {
        let raw = r#"{"hook_event_name":"Stop","transcript_path":"/t.jsonl"}"#;
        for source in ["claude", "codex"] {
            assert_eq!(
                trim_hook(source, raw).unwrap()["transcript_path"],
                "/t.jsonl"
            );
        }
    }
}

#[cfg(test)]
mod provider_tests {
    use super::*;

    #[test]
    fn antigravity_permission_gate_covers_command_and_edit_tools() {
        assert!(antigravity_needs_approval("run_command"));
        assert!(antigravity_needs_approval("write_file"));
        assert!(antigravity_needs_approval("edit_file"));
        assert!(!antigravity_needs_approval("read_file"));
        assert!(!antigravity_needs_approval("search_web"));
    }

    #[test]
    fn opencode_permission_decision_maps_to_plugin_protocol() {
        let allow = json!({"hookSpecificOutput":{"decision":{"behavior":"allow"}}});
        assert_eq!(opencode_decision(&allow).unwrap()["decision"], "allow");
        let deny = json!({"hookSpecificOutput":{"decision":{"behavior":"deny","message":"no"}}});
        let out = opencode_decision(&deny).unwrap();
        assert_eq!(out["decision"], "deny");
        assert_eq!(out["reason"], "no");
    }
}
