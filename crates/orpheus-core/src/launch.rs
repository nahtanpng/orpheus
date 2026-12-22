//! Builds the command line for each kind of agent.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use crate::agent::AgentKind;
use crate::ai_info::Homes;
use crate::status_line;

#[derive(Clone, Copy)]
pub struct Launch<'a> {
    pub kind: AgentKind,
    /// Orpheus agent id; names per-agent generated config.
    pub agent_id: &'a str,
    pub prompt: &'a str,
    /// A bot's identity and memory.
    pub system_prompt: Option<&'a str>,
    /// Ask for short answers.
    pub brief: bool,
    /// Claude: the `Explore` subagent runs on a cheap model.
    pub cheap_explore: bool,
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
    /// Folder the agent runs in.
    pub cwd: &'a Path,
    pub data_dir: &'a Path,
}

#[derive(Clone, Copy)]
pub struct Worker<'a> {
    /// Agent id of the coordinator.
    pub coordinator: &'a str,
    /// On a branch of its own, rather than in the coordinator's folder.
    pub own_branch: bool,
}

pub struct Programs {
    pub claude: String,
    pub codex: String,
    pub opencode: String,
    pub antigravity: String,
    pub shell: String,
    pub gh: String,
}

impl Default for Programs {
    fn default() -> Self {
        Programs {
            claude: "claude".into(),
            codex: "codex".into(),
            opencode: "opencode".into(),
            antigravity: "agy".into(),
            gh: "gh".into(),
            shell: default_shell(),
        }
    }
}

/// The shell of the "shell" agents. Git Bash on Windows, which has no `SHELL`.
fn default_shell() -> String {
    if cfg!(windows) {
        return crate::platform::shell_program()
            .to_string_lossy()
            .into_owned();
    }
    std::env::var("SHELL").unwrap_or_else(|_| "bash".into())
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

/// Replaces Claude Code's `Explore` subagent, which otherwise runs on the model of
/// the task. Searches and reads fill a context with text nobody needs again, so a
/// small model does them and hands back only the answer.
const CHEAP_EXPLORE: &str = r#"{"Explore":{"description":"Fast read-only search of the code and files. Use it for any lookup that takes several reads or searches, so they don't fill your context.","prompt":"You search and read code and files and report only what was asked, briefly, with file paths and line numbers.","model":"haiku","tools":["Read","Grep","Glob"]}}"#;

const COORDINATOR_GUIDE: &str = "\
# You coordinate workers
Workers are other agents in Orpheus. Split the task between them instead of doing it all yourself.
- Start one: `orpheus worker start --spec \"<task>\"`. Options: `--agent claude|codex|opencode|antigravity|bot:<name>`, `--worktree new --name <branch>`, `--model`, `--effort`. Workers already run on a cheaper default model: pass `--model` only if the user named one, or a cheaper one still (haiku) for a trivial subtask.
- Make each spec self-contained: the goal, the change, the constraints, which files it may edit, and what proves it is done.
- Workers share your folder by default. Use `--worktree new` only when they would edit the same files or their work must be reviewed apart; it branches from your branch, so commit what they need first.
- Start independent workers together, up to 4 at once, from one shell command. For long text write a file and pass `--spec-file` or `--body-file`; never use heredocs.
- Then END YOUR TURN. Never poll, sleep or loop: Orpheus wakes you with each report, question or problem.
- When woken: a `worker_done` is that worker's report. Check it with `orpheus worker diff <id>` (the changed files; add `--path <file>` for a patch, `--full` only for a small change); merge a worker's branch into yours with git; send fixes with `orpheus worker send <id> --body \"...\"`. Answer a question with the command it shows, or ask the user. An `escalation` means a worker stopped without reporting: look with `orpheus worker read <id>` (its last message; `--limit 30` adds the end of its terminal), then steer it, stop it or tell the user.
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
fn system_guide(l: &Launch<'_>) -> Option<String> {
    let parts: Vec<String> = [
        l.system_prompt.map(|s| format!("{s}\n\n{MESSAGING_GUIDE}")),
        l.coordinator.then(|| COORDINATOR_GUIDE.to_string()),
        l.worker.as_ref().map(worker_guide),
        l.brief.then(|| BRIEF_GUIDE.to_string()),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

/// Quotes a path for the command of a hook. On Windows the shell that runs it
/// is Git Bash or cmd, and only double quotes and forward slashes suit both.
fn shell_quote(s: &str) -> String {
    if cfg!(windows) {
        return format!("\"{}\"", s.replace('\\', "/"));
    }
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
    // Where Claude Code tells the plan limits. It runs the user's own one too.
    let status = format!("{} statusline", shell_quote(&cli.to_string_lossy()));
    let mut settings = json!({
        "hooks": hooks,
        "statusLine": { "type": "command", "command": status },
    });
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

pub fn opencode_hook_settings(cli: &Path) -> Value {
    json!({
        "orpheus": {
            "command": format!("{} hook opencode", shell_quote(&cli.to_string_lossy())),
            "events": ["SessionStart", "UserPromptSubmit", "PreToolUse", "PostToolUse", "PermissionRequest", "Stop"],
        }
    })
}

pub fn antigravity_hook_settings(cli: &Path) -> Value {
    let command = format!("{} hook antigravity", shell_quote(&cli.to_string_lossy()));
    json!({
        "orpheus": {
            "SessionStart": [{ "type": "command", "command": command, "timeout": 10 }],
            "PreToolUse": [{ "matcher": ".*", "hooks": [{ "type": "command", "command": command, "timeout": PERMISSION_TIMEOUT_SECS }] }],
            "PostToolUse": [{ "matcher": ".*", "hooks": [{ "type": "command", "command": command, "timeout": 10 }] }],
            "PreInvocation": [{ "type": "command", "command": command, "timeout": 10 }],
            "PostInvocation": [{ "type": "command", "command": command, "timeout": 10 }],
            "Stop": [{ "type": "command", "command": command, "timeout": 10 }],
        }
    })
}

/// How the user's status line is drawn and how often it runs.
const STATUS_LINE_OPTIONS: [&str; 3] = ["padding", "refreshInterval", "hideVimModeIndicator"];

fn keep_status_line_options(settings: &mut Value, user: &Value) {
    for key in STATUS_LINE_OPTIONS {
        if let Some(value) = user.get(key) {
            settings["statusLine"][key] = value.clone();
        }
    }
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
    let shell = crate::platform::shell_program()
        .to_string_lossy()
        .into_owned();
    (shell, wrapper.into_iter().chain(args).collect())
}

pub fn command(programs: &Programs, l: Launch<'_>) -> Result<(String, Vec<String>)> {
    let mut args = Vec::new();
    let bot = l.system_prompt.is_some();
    let system = system_guide(&l);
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
            let mut settings = claude_settings(l.cli, team);
            if let Some(user) = status_line::of_user(&Homes::from_env().claude, l.cwd) {
                keep_status_line_options(&mut settings, &user);
            }
            std::fs::write(&path, serde_json::to_vec_pretty(&settings)?)
                .context("writing the Claude settings")?;
            args.push("--settings".into());
            args.push(path.to_string_lossy().into_owned());
            args.extend(l.resume.map(|id| format!("--resume={id}")));
            // `=` keeps a value starting with `-` from becoming another option.
            args.extend(l.model.map(|m| format!("--model={m}")));
            args.extend(l.effort.map(|e| format!("--effort={e}")));
            if l.cheap_explore {
                args.push("--agents".into());
                args.push(CHEAP_EXPLORE.into());
            }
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
        AgentKind::OpenCode => {
            args.push("--standalone".into());
            if let Some(id) = l.resume {
                args.push("--session".into());
                args.push(id.into());
            }
            if !l.prompt.is_empty() {
                args.push("--prompt".into());
                args.push(l.prompt.into());
            }
            Ok((programs.opencode.clone(), args))
        }
        AgentKind::Antigravity => {
            if let Some(id) = l.resume {
                args.push("--conversation".into());
                args.push(id.into());
            }
            if let Some(m) = l.model {
                args.push("--model".into());
                args.push(m.into());
            }
            if let Some(e) = l.effort {
                args.push("--effort".into());
                args.push(e.into());
            }
            args.push("--settings".into());
            args.push(
                antigravity_settings_path(l.data_dir, l.agent_id)
                    .to_string_lossy()
                    .into_owned(),
            );
            if !l.prompt.is_empty() {
                args.push("--prompt-interactive".into());
                args.push(l.prompt.into());
            }
            Ok((programs.antigravity.clone(), args))
        }
    }
}

/// Prepares provider-specific config and hooks outside the user's files.
pub fn environment(l: &Launch<'_>) -> Result<Vec<(String, String)>> {
    match l.kind {
        AgentKind::OpenCode => opencode_environment(l),
        AgentKind::Antigravity => antigravity_environment(l),
        _ => Ok(Vec::new()),
    }
}

fn opencode_plugin_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("opencode").join("orpheus-plugin")
}

fn opencode_agent_dir(data_dir: &Path, agent_id: &str) -> PathBuf {
    data_dir.join("opencode").join("agents").join(agent_id)
}

fn antigravity_settings_path(data_dir: &Path, agent_id: &str) -> PathBuf {
    data_dir
        .join("antigravity")
        .join("agents")
        .join(agent_id)
        .join("settings.json")
}

fn opencode_environment(l: &Launch<'_>) -> Result<Vec<(String, String)>> {
    let plugin_dir = opencode_plugin_dir(l.data_dir);
    fs::create_dir_all(&plugin_dir)?;
    fs::write(
        plugin_dir.join("package.json"),
        serde_json::to_vec_pretty(&json!({
            "name": "orpheus-opencode-plugin",
            "version": "1.0.0",
            "type": "module",
            "exports": { ".": "./index.js" },
        }))?,
    )?;
    let cli = json!(l.cli.to_string_lossy());
    let plugin = OPENCODE_PLUGIN.replace("__ORPHEUS_CLI__", &cli.to_string());
    fs::write(plugin_dir.join("index.js"), plugin)?;

    let dir = opencode_agent_dir(l.data_dir, l.agent_id);
    fs::create_dir_all(&dir)?;
    let mut config = json!({ "plugins": [plugin_dir.to_string_lossy()] });
    if let Some(model) = l.model {
        config["model"] = json!(match l.effort {
            Some(effort) if !model.contains('#') => format!("{model}#{effort}"),
            _ => model.to_string(),
        });
    }
    let config_path = dir.join("opencode.json");
    fs::write(&config_path, serde_json::to_vec_pretty(&config)?)?;
    let mut env = vec![(
        "OPENCODE_CONFIG".to_string(),
        config_path.to_string_lossy().into_owned(),
    )];
    if let Some(guide) = system_guide(l) {
        let path = dir.join("guide.md");
        fs::write(&path, guide)?;
        env.push((
            "ORPHEUS_GUIDE_FILE".to_string(),
            path.to_string_lossy().into_owned(),
        ));
    }
    Ok(env)
}

#[cfg(unix)]
fn link_or_copy(src: &Path, dst: &Path) {
    if dst.exists() || dst.symlink_metadata().is_ok() {
        return;
    }
    if let Err(e) = std::os::unix::fs::symlink(src, dst) {
        eprintln!(
            "orpheus: linking {} to {}: {e}",
            src.display(),
            dst.display()
        );
    }
}

#[cfg(windows)]
fn link_or_copy(src: &Path, dst: &Path) {
    if dst.exists() || dst.symlink_metadata().is_ok() {
        return;
    }
    let result = if src.is_dir() {
        std::os::windows::fs::symlink_dir(src, dst)
    } else {
        std::os::windows::fs::symlink_file(src, dst)
    };
    if let Err(e) = result {
        eprintln!(
            "orpheus: linking {} to {}: {e}",
            src.display(),
            dst.display()
        );
    }
}

fn antigravity_environment(l: &Launch<'_>) -> Result<Vec<(String, String)>> {
    let home = l.data_dir.join("antigravity").join("home");
    let gemini = home.join(".gemini");
    let config = gemini.join("config");
    fs::create_dir_all(&config)?;
    fs::create_dir_all(home.join(".config"))?;
    fs::create_dir_all(home.join(".cache"))?;

    let real_home = crate::platform::home_dir().unwrap_or_default();
    let real_gemini = real_home.join(".gemini");
    if let Ok(entries) = fs::read_dir(&real_gemini) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name == "config" || name == "antigravity" || name == "antigravity-ide" {
                continue;
            }
            link_or_copy(&entry.path(), &gemini.join(&name));
        }
    }
    let real_config = real_gemini.join("config");
    if let Ok(entries) = fs::read_dir(&real_config) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            if name == "hooks.json" {
                continue;
            }
            link_or_copy(&entry.path(), &config.join(&name));
        }
    }
    link_or_copy(
        &real_home.join(".config/antigravity"),
        &home.join(".config/antigravity"),
    );
    link_or_copy(
        &real_home.join(".cache/antigravity"),
        &home.join(".cache/antigravity"),
    );

    let mut hooks: Value = fs::read_to_string(real_config.join("hooks.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    let command = format!("{} hook antigravity", shell_quote(&l.cli.to_string_lossy()));
    let simple =
        |timeout: u64| json!([{ "type": "command", "command": command, "timeout": timeout }]);
    let matched = |timeout: u64| {
        json!([{
            "matcher": ".*",
            "hooks": [{ "type": "command", "command": command, "timeout": timeout }]
        }])
    };
    hooks["orpheus"] = json!({
        "SessionStart": simple(10),
        "PreInvocation": simple(10),
        "PreToolUse": matched(PERMISSION_TIMEOUT_SECS + 30),
        "PostToolUse": matched(10),
        "Stop": simple(10),
    });
    fs::write(
        config.join("hooks.json"),
        serde_json::to_vec_pretty(&hooks)?,
    )?;

    let dir = l
        .data_dir
        .join("antigravity")
        .join("agents")
        .join(l.agent_id);
    fs::create_dir_all(&dir)?;
    let mut trusted: Vec<Value> =
        fs::read_to_string(real_home.join(".gemini/antigravity-cli/settings.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v["trustedWorkspaces"].as_array().cloned())
            .unwrap_or_default();
    let cwd = l.cwd.to_string_lossy().into_owned();
    if !trusted.iter().any(|v| v.as_str() == Some(cwd.as_str())) {
        trusted.push(json!(cwd));
    }
    fs::write(
        antigravity_settings_path(l.data_dir, l.agent_id),
        serde_json::to_vec_pretty(&json!({ "trustedWorkspaces": trusted }))?,
    )?;
    let mut env = vec![
        ("HOME".into(), home.to_string_lossy().into_owned()),
        (
            "XDG_CONFIG_HOME".into(),
            home.join(".config").to_string_lossy().into_owned(),
        ),
        (
            "XDG_CACHE_HOME".into(),
            home.join(".cache").to_string_lossy().into_owned(),
        ),
    ];
    if let Some(guide) = system_guide(l) {
        let path = dir.join("guide.md");
        fs::write(&path, guide)?;
        env.push((
            "ORPHEUS_GUIDE_FILE".into(),
            path.to_string_lossy().into_owned(),
        ));
    }
    Ok(env)
}

const OPENCODE_PLUGIN: &str = r#"import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";

const CLI = __ORPHEUS_CLI__;

function guide() {
  const file = process.env.ORPHEUS_GUIDE_FILE;
  if (!file || !existsSync(file)) return "";
  try { return readFileSync(file, "utf8"); } catch { return ""; }
}

function emit(event, payload) {
  try {
    const input = JSON.stringify({ hook_event_name: event, ...payload });
    const result = spawnSync(CLI, ["hook", "opencode"], {
      input,
      encoding: "utf8",
      timeout: event === "PermissionRequest" ? 590000 : 5000,
      shell: process.platform === "win32",
    });
    const out = (result.stdout || "").trim();
    return out ? JSON.parse(out) : {};
  } catch {
    return {};
  }
}

function sessionId(obj) {
  return obj?.sessionID ?? obj?.sessionId ?? obj?.data?.sessionID ?? "";
}

function onEvent(event) {
  const id = sessionId(event);
  if (event.type === "session.created") emit("SessionStart", { session_id: id });
  if (event.type === "session.idle") emit("Stop", { session_id: id });
}

export default {
  id: "orpheus",
  async setup(ctx) {
    const controller = new AbortController();
    (async () => {
      for await (const event of ctx.event.subscribe({ signal: controller.signal })) {
        onEvent(event);
      }
    })().catch(() => {});
    if (ctx.session?.hook) {
      const system = guide();
      if (system) {
        await ctx.session.hook("context", (event) => {
          event.system.push({ type: "text", text: system });
        });
      }
      await ctx.session.hook("prompt", (event) => {
        emit("UserPromptSubmit", {
          session_id: sessionId(event),
          prompt: event?.prompt?.text ?? event?.prompt ?? "",
        });
      });
    }
    if (ctx.tool?.hook) {
      await ctx.tool.hook("execute.before", async (event) => {
        const tool = event?.tool ?? event?.name ?? "";
        const input = event?.input ?? event?.args ?? {};
        if (tool === "question" || tool === "ask_question") {
          const reply = emit("QuestionRequest", {
            session_id: sessionId(event),
            tool_input: input,
          });
          if (reply?.answer) throw new Error(`The user answered: ${reply.answer}`);
        }
        emit("PreToolUse", {
          session_id: sessionId(event),
          tool_name: tool,
          tool_input: input,
        });
      });
      await ctx.tool.hook("execute.after", (event) => {
        emit("PostToolUse", {
          session_id: sessionId(event),
          tool_name: event?.tool ?? event?.name ?? "",
          tool_input: event?.input ?? {},
        });
      });
    }
    if (ctx.permission?.hook) {
      await ctx.permission.hook("evaluate", async (event) => {
        if (event.effect !== "ask") return;
        const decision = emit("PermissionRequest", {
          session_id: sessionId(event),
          tool_name: event.action ?? "permission",
          tool_input: {
            resources: event.resources ?? [],
            action: event.action ?? "",
            metadata: event.metadata ?? {},
          },
        });
        if (decision?.decision === "allow") {
          event.effect = "allow";
        } else if (decision?.decision === "deny") {
          event.effect = "deny";
          event.message = decision?.reason || decision?.message || "The user denied it.";
        }
      });
    }
    return () => controller.abort();
  },
  async server() {
    const system = guide();
    return {
      "experimental.chat.system.transform": async (_input, output) => {
        if (system && Array.isArray(output?.system)) output.system.push(system);
      },
      event: async ({ event }) => onEvent(event),
      "tool.execute.before": async (input, output) => {
        const tool = input?.tool ?? "";
        const args = output?.args ?? {};
        if (tool === "question" || tool === "ask_question") {
          const reply = emit("QuestionRequest", {
            session_id: sessionId(input),
            tool_input: args,
          }, 600);
          if (reply?.answer) throw new Error(`The user answered: ${reply.answer}`);
        }
        emit("PreToolUse", {
          session_id: sessionId(input),
          tool_name: tool,
          tool_input: args,
        });
      },
      "tool.execute.after": async (input) => {
        emit("PostToolUse", {
          session_id: sessionId(input),
          tool_name: input?.tool ?? "",
          input: input?.args ?? {},
        });
      },
      "permission.ask": async (input, output) => {
        if (output.status !== "ask") return;
        const decision = emit("PermissionRequest", {
          session_id: sessionId(input),
          tool_name: input?.type ?? input?.permission ?? "permission",
          tool_input: input ?? {},
        });
        if (decision?.decision === "allow") output.status = "allow";
        else if (decision?.decision === "deny") output.status = "deny";
      },
    };
  },
};
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brief_answers_are_asked_without_turning_the_agent_into_a_bot() {
        let dir = tempfile::tempdir().unwrap();
        let args = |kind, brief, system_prompt| {
            let launch = Launch {
                kind,
                cheap_explore: false,
                agent_id: "test",
                prompt: "",
                system_prompt,
                brief,
                coordinator: false,
                worker: None,
                model: None,
                effort: None,
                resume: None,
                cli: Path::new("/x/orpheus"),
                cwd: dir.path(),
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
                cheap_explore: false,
                agent_id: "test",
                prompt: "",
                system_prompt: None,
                brief: false,
                coordinator,
                worker,
                model: None,
                effort: None,
                resume: None,
                cli: Path::new("/x/orpheus"),
                cwd: dir.path(),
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

    /// What `shell_quote` wraps a path in.
    fn quote_mark() -> char {
        if cfg!(windows) { '"' } else { '\'' }
    }

    #[test]
    fn the_status_line_keeps_how_the_user_draws_theirs() {
        let mut settings = claude_settings(Path::new("/x/orpheus"), false);
        let user = json!({"type": "command", "command": "mine", "padding": 2});
        keep_status_line_options(&mut settings, &user);
        assert_eq!(
            settings["statusLine"],
            json!({"type": "command", "command": format!("{q}/x/orpheus{q} statusline", q = quote_mark()), "padding": 2})
        );
    }
}

#[cfg(test)]
mod new_provider_tests {
    use super::*;

    #[test]
    fn claude_searches_run_on_a_cheap_model_only_when_asked() {
        let dir = tempfile::tempdir().unwrap();
        let args = |kind, cheap_explore| {
            let launch = Launch {
                kind,
                cheap_explore,
                agent_id: "test",
                prompt: "",
                system_prompt: None,
                brief: false,
                coordinator: false,
                worker: None,
                model: None,
                effort: None,
                resume: None,
                cli: Path::new("orpheus"),
                cwd: dir.path(),
                data_dir: dir.path(),
            };
            command(&Programs::default(), launch).unwrap().1
        };
        let on = args(AgentKind::Claude, true);
        let at = on.iter().position(|a| a == "--agents").expect("--agents");
        let agents: serde_json::Value = serde_json::from_str(&on[at + 1]).unwrap();
        assert_eq!(agents["Explore"]["model"], "haiku");
        assert!(!args(AgentKind::Claude, false).contains(&"--agents".to_string()));
        assert!(!args(AgentKind::Codex, true).contains(&"--agents".to_string()));
    }

    #[test]
    fn opencode_launch_generates_isolated_plugin_and_config() {
        let dir = tempfile::tempdir().unwrap();
        let launch = Launch {
            kind: AgentKind::OpenCode,
            cheap_explore: false,
            agent_id: "agent-1",
            prompt: "fix it",
            system_prompt: Some("You are a bot"),
            brief: false,
            coordinator: false,
            worker: None,
            model: Some("opencode-go/deepseek-v4.1-flash"),
            effort: Some("high"),
            resume: Some("ses_123"),
            cli: Path::new("/x/orpheus"),
            cwd: dir.path(),
            data_dir: dir.path(),
        };
        let (program, args) = command(&Programs::default(), launch).unwrap();
        assert_eq!(program, "opencode");
        assert!(args.contains(&"--standalone".to_string()));
        assert!(args.contains(&"--session".to_string()));
        assert!(args.contains(&"ses_123".to_string()));
        assert!(args.contains(&"--prompt".to_string()));
        let env = environment(&launch).unwrap();
        let config_path =
            PathBuf::from(&env.iter().find(|(k, _)| k == "OPENCODE_CONFIG").unwrap().1);
        let config: Value =
            serde_json::from_str(&std::fs::read_to_string(&config_path).unwrap()).unwrap();
        assert_eq!(config["model"], "opencode-go/deepseek-v4.1-flash#high");
        assert!(
            config["plugins"][0]
                .as_str()
                .unwrap()
                .ends_with("orpheus-plugin")
        );
        let plugin = config_path
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("orpheus-plugin/index.js");
        assert!(plugin.is_file());
        let guide =
            std::fs::read_to_string(config_path.parent().unwrap().join("guide.md")).unwrap();
        assert!(guide.contains("You are a bot"));
    }

    #[test]
    fn antigravity_launch_writes_isolated_hooks_and_settings() {
        let dir = tempfile::tempdir().unwrap();
        let launch = Launch {
            kind: AgentKind::Antigravity,
            cheap_explore: false,
            agent_id: "agent-2",
            prompt: "fix it",
            system_prompt: None,
            brief: true,
            coordinator: true,
            worker: None,
            model: Some("gemini-4-hydrogen-high"),
            effort: Some("high"),
            resume: Some("conv-1"),
            cli: Path::new("/x/orpheus"),
            cwd: dir.path(),
            data_dir: dir.path(),
        };
        let (program, args) = command(&Programs::default(), launch).unwrap();
        assert_eq!(program, "agy");
        assert!(args.windows(2).any(|w| w == ["--conversation", "conv-1"]));
        assert!(
            args.windows(2)
                .any(|w| w == ["--model", "gemini-4-hydrogen-high"])
        );
        assert!(args.windows(2).any(|w| w == ["--effort", "high"]));
        assert!(args.windows(2).any(|w| w[0] == "--prompt-interactive"));
        let env = environment(&launch).unwrap();
        let home = PathBuf::from(&env.iter().find(|(k, _)| k == "HOME").unwrap().1);
        let hooks: Value = serde_json::from_str(
            &std::fs::read_to_string(home.join(".gemini/config/hooks.json")).unwrap(),
        )
        .unwrap();
        assert!(hooks["orpheus"]["SessionStart"].is_array());
        let settings: Value = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join("antigravity/agents/agent-2/settings.json"))
                .unwrap(),
        )
        .unwrap();
        let cwd = dir.path().to_string_lossy().into_owned();
        assert!(
            settings["trustedWorkspaces"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v.as_str() == Some(cwd.as_str()))
        );
        assert!(env.iter().any(|(k, _)| k == "ORPHEUS_GUIDE_FILE"));
    }
}
