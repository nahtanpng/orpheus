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
    /// Splits its task between workers.
    pub coordinator: bool,
    /// Set when a coordinator started this agent.
    pub worker: Option<Worker<'a>>,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    /// Session to continue instead of starting a new one.
    pub resume: Option<&'a str>,
    /// Script the hooks and bots use to talk to Orpheus.
    pub cli: &'a Path,
    pub data_dir: &'a Path,
}

pub struct Worker<'a> {
    /// Agent id of the coordinator.
    pub coordinator: &'a str,
    /// On a branch of its own, rather than in the coordinator's folder.
    pub own_branch: bool,
}

pub struct Programs {
    pub claude: String,
    pub codex: String,
    pub shell: String,
    pub gh: String,
}

impl Default for Programs {
    fn default() -> Self {
        Programs {
            claude: "claude".into(),
            codex: "codex".into(),
            gh: "gh".into(),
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

const COORDINATOR_GUIDE: &str = "\
# You coordinate workers
Workers are other agents in Orpheus. Split the task between them instead of doing it all yourself.
- Start one: `orpheus worker start --spec \"<task>\"`. Options: `--agent claude|codex|bot:<name>`, `--worktree new --name <branch>`, `--model`, `--effort` (model only if the user named one).
- Make each spec self-contained: the goal, the change, the constraints, which files it may edit, and what proves it is done.
- Workers share your folder by default. Use `--worktree new` only when they would edit the same files or their work must be reviewed apart; it branches from your branch, so commit what they need first.
- Start independent workers together, up to 4 at once, from one shell command. For long text write a file and pass `--spec-file` or `--body-file`; never use heredocs.
- Then END YOUR TURN. Never poll, sleep or loop: Orpheus wakes you with each report, question or problem.
- When woken: a `worker_done` is that worker's report. Check it with `orpheus worker diff <id>`; merge a worker's branch into yours with git; send fixes with `orpheus worker send <id> --body \"...\"`. Answer a question with the command it shows, or ask the user. An `escalation` means a worker stopped without reporting: look with `orpheus worker read <id>`, then steer it, stop it or tell the user.
- Other commands: `orpheus worker ls`, `orpheus worker stop <id>`.
- When every worker has settled, tell the user for each one: the outcome, the evidence and what is still open.";

fn worker_guide(w: &Worker<'_>) -> String {
    let commit = if w.own_branch {
        "You are on a branch of your own: commit your work there before reporting."
    } else {
        "You share your coordinator's folder: edit only what your task says and don't commit."
    };
    format!(
        "\
# You are a worker
Your coordinator is agent:{id}. {commit}
- When your task ends, report exactly once: `orpheus worker done --outcome succeeded|failed --body \"<what you did, what you found, what remains>\"`, then end your turn.
- `failed` only when you could not finish. Finished work with bad results is `succeeded`, with the problems listed.
- To ask something: `orpheus send --to agent:{id} --type question --body \"...\"`, then end your turn; the answer wakes you.
- A later message from your coordinator is more work: report again when it ends.",
        id = w.coordinator
    )
}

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
        settings["permissions"] = json!({ "allow": [
                "Bash(orpheus send:*)",
                "Bash(orpheus ls:*)",
                "Bash(orpheus worker:*)",
            ] });
    }
    settings
}

/// Runs the command in `ORPHEUS_SETUP` in the agent's terminal, then becomes the
/// agent. The `orpheus` in `ORPHEUS_CLI` tells the card how it is going.
const SETUP_SCRIPT: &str = r#"
trap : INT
while :; do
  sh -c "$ORPHEUS_SETUP"
  code=$?
  [ "$code" -eq 0 ] && break
  "$ORPHEUS_CLI" setup-status "$code"
  printf '\nSetup failed (exit %s). Enter retries it, s then Enter starts without it.\n' "$code"
  read -r answer || exit "$code"
  [ "$answer" = s ] && break
  "$ORPHEUS_CLI" setup-status
done
"$ORPHEUS_CLI" setup-status 0
trap - INT
exec "$@"
"#;

pub fn after_setup(program: String, args: Vec<String>) -> (String, Vec<String>) {
    let wrapper = ["-c", SETUP_SCRIPT, "sh", &program].map(String::from);
    ("sh".into(), wrapper.into_iter().chain(args).collect())
}

pub fn command(programs: &Programs, l: Launch<'_>) -> Result<(String, Vec<String>)> {
    let mut args = Vec::new();
    let bot = l.system_prompt.is_some();
    let parts: Vec<String> = [
        l.system_prompt.map(|s| format!("{s}\n\n{MESSAGING_GUIDE}")),
        l.coordinator.then(|| COORDINATOR_GUIDE.to_string()),
        l.worker.as_ref().map(worker_guide),
        l.brief.then(|| BRIEF_GUIDE.to_string()),
    ]
    .into_iter()
    .flatten()
    .collect();
    let system = (!parts.is_empty()).then(|| parts.join("\n\n"));
    // Agents that talk to others may run `orpheus` without asking.
    let team = bot || l.coordinator || l.worker.is_some();
    match l.kind {
        AgentKind::Shell => Ok((programs.shell.clone(), args)),
        AgentKind::Claude => {
            let name = if team {
                "claude-bot-settings.json"
            } else {
                "claude-settings.json"
            };
            let path = l.data_dir.join(name);
            std::fs::write(
                &path,
                serde_json::to_vec_pretty(&claude_settings(l.cli, team))?,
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
            if l.resume.is_some() || !l.prompt.is_empty() {
                args.push("--".into());
                args.extend(l.resume.map(String::from));
                if !l.prompt.is_empty() {
                    args.push(l.prompt.into());
                }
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
                coordinator: false,
                worker: None,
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

    #[test]
    fn coordinators_and_workers_get_their_guide_and_the_orpheus_commands() {
        let dir = tempfile::tempdir().unwrap();
        let args = |coordinator, worker| {
            let launch = Launch {
                kind: AgentKind::Claude,
                prompt: "",
                system_prompt: None,
                brief: false,
                coordinator,
                worker,
                model: None,
                effort: None,
                resume: None,
                cli: Path::new("/x/orpheus"),
                data_dir: dir.path(),
            };
            command(&Programs::default(), launch).unwrap().1.join(" ")
        };
        let lead = args(true, None);
        assert!(lead.contains("You coordinate workers"));
        assert!(lead.contains("claude-bot-settings.json"));
        let worker = args(
            false,
            Some(Worker {
                coordinator: "abc",
                own_branch: true,
            }),
        );
        assert!(worker.contains("agent:abc") && worker.contains("commit your work"));
        let settings = claude_settings(Path::new("/x/orpheus"), true);
        assert!(
            settings["permissions"]["allow"]
                .to_string()
                .contains("orpheus worker")
        );
    }
}
