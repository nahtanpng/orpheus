//! Builds the command line for each kind of agent.

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::agent::AgentKind;

pub struct Launch<'a> {
    pub kind: AgentKind,
    pub prompt: &'a str,
    /// A bot's identity and memory.
    pub system_prompt: Option<&'a str>,
    /// Ask for short answers.
    pub brief: bool,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    /// Session to continue instead of starting a new one.
    pub resume: Option<&'a str>,
    /// Script the hooks and bots use to talk to Orpheus.
    pub cli: &'a Path,
    pub data_dir: &'a Path,
}

pub struct Programs {
    pub claude: String,
    pub codex: String,
    pub shell: String,
}

impl Default for Programs {
    fn default() -> Self {
        Programs {
            claude: "claude".into(),
            codex: "codex".into(),
            shell: std::env::var("SHELL").unwrap_or_else(|_| "bash".into()),
        }
    }
}

const HOOK_EVENTS: [&str; 10] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PostToolUseFailure",
    "PermissionRequest",
    "Notification",
    "Stop",
    "SubagentStart",
    "SubagentStop",
];

pub const PERMISSION_TIMEOUT_SECS: u64 = 600;

/// Codex asks the user to review these once, in its terminal, before running them.
const CODEX_HOOK_EVENTS: [&str; 9] = [
    "SessionStart",
    "UserPromptSubmit",
    "PreToolUse",
    "PostToolUse",
    "PermissionRequest",
    "Stop",
    "Interrupt",
    "SubagentStart",
    "SubagentStop",
];

const BRIEF_GUIDE: &str = "\
# Save tokens
- Answer briefly. No recaps, no preambles.
- Show only the code that changed.
- Read only the files and lines you need.";

const MESSAGING_GUIDE: &str = "\
# Messaging in Orpheus
- Ask another bot: `orpheus send --to bot:<name> --type question --subject \"...\" --body \"...\"` and end your turn; the reply wakes you up.
- Reply: use the command at the end of the question.
- Hand the work off: `orpheus send --to bot:<name> --type handoff --worktree <branch> --subject \"...\" --body-file <file>`.
- See who is running: `orpheus ls`.";

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The `-c` overrides that point Codex's hooks at Orpheus. JSON strings are
/// valid TOML strings.
fn codex_hooks(cli: &Path) -> impl Iterator<Item = String> {
    let command = json!(format!(
        "{} hook codex",
        shell_quote(&cli.to_string_lossy())
    ));
    CODEX_HOOK_EVENTS.iter().flat_map(move |event| {
        let timeout = match *event {
            // The permission request waits for the user to answer through Orpheus.
            "PermissionRequest" => PERMISSION_TIMEOUT_SECS,
            // The most Codex allows for this one.
            "Interrupt" => 3,
            _ => 5,
        };
        [
            "-c".to_string(),
            format!(
                "hooks.{event}=[{{hooks=[{{type=\"command\",command={command},timeout={timeout}}}]}}]"
            ),
        ]
    })
}

/// The hooks `codex_hooks` sets, in the shape of a settings file.
pub fn codex_hook_settings(cli: &Path) -> Value {
    let command = format!("{} hook codex", shell_quote(&cli.to_string_lossy()));
    let hooks: serde_json::Map<String, Value> = CODEX_HOOK_EVENTS
        .iter()
        .map(|event| {
            let entry = json!([{ "hooks": [{ "type": "command", "command": command }] }]);
            (event.to_string(), entry)
        })
        .collect();
    json!({ "hooks": hooks })
}

/// Settings passed through `--settings`: the user's files are not touched.
pub fn claude_settings(cli: &Path, allow_messaging: bool) -> Value {
    let command = format!("{} hook claude", shell_quote(&cli.to_string_lossy()));
    let hooks: serde_json::Map<String, Value> = HOOK_EVENTS
        .iter()
        .map(|event| {
            // The permission request waits for the user to answer through Orpheus.
            let timeout = if *event == "PermissionRequest" { PERMISSION_TIMEOUT_SECS } else { 5 };
            let entry = json!([{ "hooks": [{ "type": "command", "command": command, "timeout": timeout }] }]);
            (event.to_string(), entry)
        })
        .collect();
    let mut settings = json!({ "hooks": hooks });
    if allow_messaging {
        // Without this every message between bots would stop on a permission request.
        settings["permissions"] =
            json!({ "allow": ["Bash(orpheus send:*)", "Bash(orpheus ls:*)"] });
    }
    settings
}

pub fn command(programs: &Programs, l: Launch<'_>) -> Result<(String, Vec<String>)> {
    let mut args = Vec::new();
    let bot = l.system_prompt.is_some();
    let parts: Vec<String> = [
        l.system_prompt.map(|s| format!("{s}\n\n{MESSAGING_GUIDE}")),
        l.brief.then(|| BRIEF_GUIDE.to_string()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let system = (!parts.is_empty()).then(|| parts.join("\n\n"));
    match l.kind {
        AgentKind::Shell => Ok((programs.shell.clone(), args)),
        AgentKind::Claude => {
            let name = if bot {
                "claude-bot-settings.json"
            } else {
                "claude-settings.json"
            };
            let path = l.data_dir.join(name);
            std::fs::write(
                &path,
                serde_json::to_vec_pretty(&claude_settings(l.cli, bot))?,
            )
            .context("writing the Claude settings")?;
            args.push("--settings".into());
            args.push(path.to_string_lossy().into_owned());
            args.extend(l.resume.map(|id| format!("--resume={id}")));
            // `=` keeps a value starting with `-` from becoming another option.
            args.extend(l.model.map(|m| format!("--model={m}")));
            args.extend(l.effort.map(|e| format!("--effort={e}")));
            if let Some(s) = system {
                args.push("--append-system-prompt".into());
                args.push(s);
            }
            if !l.prompt.is_empty() {
                args.push("--".into());
                args.push(l.prompt.into());
            }
            Ok((programs.claude.clone(), args))
        }
        AgentKind::Codex => {
            if l.resume.is_some() {
                args.push("resume".into());
            }
            args.extend(codex_hooks(l.cli));
            // Still reports the end of a turn if the hooks were not trusted.
            let notify = json!([l.cli.to_string_lossy(), "hook", "codex"]);
            args.push("-c".into());
            args.push(format!("notify={notify}"));
            args.extend(l.model.map(|m| format!("--model={m}")));
            if let Some(e) = l.effort {
                args.push("-c".into());
                args.push(format!("model_reasoning_effort={}", json!(e)));
            }
            if let Some(s) = system {
                args.push("-c".into());
                args.push(format!("developer_instructions={}", json!(s)));
            }
            if let Some(id) = l.resume {
                args.push("--".into());
                args.push(id.into());
            } else if !l.prompt.is_empty() {
                args.push("--".into());
                args.push(l.prompt.into());
            }
            Ok((programs.codex.clone(), args))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brief_answers_are_asked_without_turning_the_agent_into_a_bot() {
        let dir = tempfile::tempdir().unwrap();
        let args = |kind, brief, system_prompt| {
            let launch = Launch {
                kind,
                prompt: "",
                system_prompt,
                brief,
                model: None,
                effort: None,
                resume: None,
                cli: Path::new("/x/orpheus"),
                data_dir: dir.path(),
            };
            command(&Programs::default(), launch).unwrap().1.join(" ")
        };
        let plain = args(AgentKind::Claude, false, None);
        assert!(!plain.contains("--append-system-prompt"));
        let brief = args(AgentKind::Claude, true, None);
        assert!(brief.contains("Save tokens") && brief.contains("claude-settings.json"));
        assert!(!brief.contains("Messaging in Orpheus"));
        let bot = args(AgentKind::Claude, true, Some("I am dev"));
        assert!(bot.contains("claude-bot-settings.json") && bot.contains("Save tokens"));
        assert!(args(AgentKind::Codex, true, None).contains("developer_instructions="));
    }
}
