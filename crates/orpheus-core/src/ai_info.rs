//! What shapes an agent's behaviour, read from disk and from its transcript.
//! Read-only and best-effort: a file that can't be read is reported, not fatal.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::agent::{Agent, AgentKind};
use crate::bots;

/// Where each program keeps the user's configuration.
pub struct Homes {
    pub user: PathBuf,
    pub claude: PathBuf,
    pub codex: PathBuf,
    pub opencode: PathBuf,
    pub antigravity: PathBuf,
}

impl Homes {
    pub fn from_env() -> Homes {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let user = crate::platform::home_dir().unwrap_or_default();
        Homes {
            claude: var("CLAUDE_CONFIG_DIR").map_or_else(|| user.join(".claude"), PathBuf::from),
            codex: var("CODEX_HOME").map_or_else(|| user.join(".codex"), PathBuf::from),
            opencode: var("XDG_CONFIG_HOME").map_or_else(
                || user.join(".config/opencode"),
                |d| PathBuf::from(d).join("opencode"),
            ),
            antigravity: user.join(".gemini/antigravity-cli"),
            user,
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct AgentInfo {
    pub memory: Vec<Doc>,
    pub context: Option<ContextUse>,
    pub rules: Vec<Doc>,
    pub skills: Vec<Skill>,
    pub mcp: Vec<McpServer>,
    pub hooks: Vec<HookEntry>,
    pub problems: Vec<Problem>,
}

#[derive(Debug, Serialize)]
pub struct Doc {
    pub scope: &'static str,
    pub path: String,
    pub content: String,
}

#[derive(Debug, Serialize)]
pub struct Problem {
    pub path: String,
    pub error: String,
}

#[derive(Debug, Serialize)]
pub struct ContextUse {
    pub used_tokens: u64,
    pub window_tokens: u64,
    pub model: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Skill {
    pub scope: &'static str,
    pub name: String,
    pub description: String,
    pub path: String,
}

/// Never carries `env`, `headers` or arguments: they can hold secrets.
#[derive(Debug, Serialize)]
pub struct McpServer {
    pub scope: &'static str,
    pub name: String,
    pub transport: String,
    pub target: String,
}

#[derive(Debug, Serialize)]
pub struct HookEntry {
    pub scope: &'static str,
    pub event: String,
    pub command: String,
    pub orpheus: bool,
}

/// `orpheus` holds the settings Orpheus adds when it starts the agent.
pub fn collect(agent: &Agent, bots_dir: &Path, homes: &Homes, orpheus: &Value) -> AgentInfo {
    let mut info = AgentInfo::default();
    if agent.kind == AgentKind::Shell {
        return info;
    }
    if let Some(name) = &agent.bot
        && let Ok(bot) = bots::load(bots_dir, name)
    {
        for (file, content) in [("SOUL.md", bot.soul), ("MEMORY.md", bot.memory)] {
            info.memory.push(Doc {
                scope: "bot",
                path: Path::new(&bot.dir)
                    .join(file)
                    .to_string_lossy()
                    .into_owned(),
                content,
            });
        }
    }
    let cwd = Path::new(&agent.cwd);
    let root = cwd
        .ancestors()
        .find(|d| d.join(".git").exists())
        .unwrap_or(cwd);
    match agent.kind {
        AgentKind::Claude => claude(&mut info, agent, cwd, root, homes),
        AgentKind::Codex => codex(&mut info, agent, cwd, root, homes),
        AgentKind::OpenCode => opencode(&mut info, cwd, root, homes),
        AgentKind::Antigravity => antigravity(&mut info, cwd, root, homes),
        AgentKind::Shell => {}
    }
    permissions(&mut info, "orpheus", "added by Orpheus".into(), orpheus);
    hooks(&mut info, "orpheus", orpheus, true);
    info
}

fn claude(info: &mut AgentInfo, agent: &Agent, cwd: &Path, root: &Path, homes: &Homes) {
    // The transcript tells which account folder this run uses.
    let transcript = agent.transcript_path.as_deref().map(Path::new);
    let config = transcript
        .and_then(|t| t.ancestors().nth(2))
        .filter(|projects| projects.ends_with("projects"))
        .and_then(Path::parent)
        .unwrap_or(&homes.claude);

    doc(info, "user", &config.join("CLAUDE.md"));
    let mut dirs: Vec<&Path> = cwd.ancestors().collect();
    dirs.reverse();
    for dir in dirs {
        doc(info, "project", &dir.join("CLAUDE.md"));
        doc(info, "project", &dir.join(".claude/CLAUDE.md"));
        doc(info, "local", &dir.join("CLAUDE.local.md"));
    }

    let project = root.join(".claude");
    for (scope, dir) in [("user", config), ("project", project.as_path())] {
        for path in markdown_files(&dir.join("rules")) {
            if let Some(content) = read(info, &path) {
                info.rules.push(doc_of(scope, &path, content));
            }
        }
        skills(info, scope, &dir.join("skills"));
    }
    for (scope, path) in [
        ("user", config.join("settings.json")),
        ("project", project.join("settings.json")),
        ("local", project.join("settings.local.json")),
    ] {
        if let Some(settings) = json(info, &path) {
            permissions(info, scope, path.to_string_lossy().into_owned(), &settings);
            hooks(info, scope, &settings, false);
        }
    }

    let state = if config == homes.user.join(".claude") {
        homes.user.join(".claude.json")
    } else {
        config.join(".claude.json")
    };
    if let Some(state) = json(info, &state) {
        servers(info, "user", &state["mcpServers"]);
        // A worktree is filed under the repository it came from.
        // Claude Code files Windows folders with forward slashes.
        let mut keys = vec![agent.project.clone(), agent.cwd.clone()];
        keys.extend(
            keys.iter()
                .map(|k| k.replace('\\', "/"))
                .collect::<Vec<_>>(),
        );
        keys.dedup();
        for key in keys {
            servers(
                info,
                "local",
                &state["projects"][key.as_str()]["mcpServers"],
            );
        }
    }
    if let Some(file) = json(info, &root.join(".mcp.json")) {
        servers(info, "project", &file["mcpServers"]);
    }

    info.context = transcript.and_then(transcript_usage).map(|u| {
        let model = u.model.or_else(|| agent.model.clone());
        let window = u.window_tokens.unwrap_or_else(|| {
            claude_window(model.as_deref(), agent.model.as_deref(), u.used_tokens)
        });
        ContextUse {
            used_tokens: u.used_tokens,
            window_tokens: window,
            model,
        }
    });
}

/// The transcript doesn't say how large the window is.
fn claude_window(model: Option<&str>, asked: Option<&str>, used: u64) -> u64 {
    let large = [model, asked].into_iter().flatten().any(|m| {
        m.ends_with("[1m]")
            || [
                "claude-sonnet-5",
                "claude-opus-5",
                "claude-fable-5",
                "claude-haiku-5",
            ]
            .iter()
            .any(|p| m.starts_with(p))
    });
    if large || used > 200_000 {
        1_000_000
    } else {
        200_000
    }
}

fn codex(info: &mut AgentInfo, agent: &Agent, cwd: &Path, root: &Path, homes: &Homes) {
    let known = agent.transcript_path.as_deref().map(PathBuf::from);
    let home = known
        .as_deref()
        .and_then(|t| t.ancestors().find(|d| d.ends_with("sessions")))
        .and_then(Path::parent)
        .map_or_else(|| homes.codex.clone(), Path::to_path_buf);
    let transcript = known.or_else(|| {
        let session = agent.session_id.as_deref()?;
        rollout(&home.join("sessions"), &format!("-{session}.jsonl"), 4)
    });

    let mut dirs: Vec<&Path> = cwd
        .ancestors()
        .take_while(|d| d.starts_with(root))
        .collect();
    dirs.reverse();
    agents_md(info, "user", &home);
    for dir in dirs {
        agents_md(info, "project", dir);
    }

    skills(info, "user", &home.join("skills"));
    skills(info, "user", &homes.user.join(".agents/skills"));
    skills(info, "project", &root.join(".agents/skills"));

    let path = home.join("config.toml");
    if let Some(text) = read(info, &path) {
        match toml::from_str::<Value>(&text) {
            Ok(config) => {
                let rules: Vec<String> = ["approval_policy", "sandbox_mode"]
                    .iter()
                    .filter_map(|k| Some(format!("{k} = {}", config.get(k)?)))
                    .collect();
                if !rules.is_empty() {
                    info.rules.push(doc_of("user", &path, rules.join("\n")));
                }
                servers(info, "user", &config["mcp_servers"]);
                hooks(info, "user", &config, false);
            }
            // The parser's message quotes the file, which may hold secrets.
            Err(_) => problem(info, &path, "not valid TOML"),
        }
    }
    if let Some(file) = json(info, &home.join("hooks.json")) {
        hooks(info, "user", &file, false);
    }

    info.context = transcript
        .as_deref()
        .and_then(transcript_usage)
        .and_then(|u| {
            Some(ContextUse {
                used_tokens: u.used_tokens,
                window_tokens: u.window_tokens?,
                model: u.model.or_else(|| agent.model.clone()),
            })
        });
}

/// Codex reads the override in place of the regular file.
fn agents_md(info: &mut AgentInfo, scope: &'static str, dir: &Path) {
    let file = dir.join("AGENTS.override.md");
    if file.exists() {
        doc(info, scope, &file);
    } else {
        doc(info, scope, &dir.join("AGENTS.md"));
    }
}

/// Sessions are filed by year, month and day.
fn rollout(dir: &Path, suffix: &str, depth: u8) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().find_map(|e| {
        let path = e.path();
        if path.is_dir() {
            (depth > 1).then(|| rollout(&path, suffix, depth - 1))?
        } else {
            e.file_name().to_str()?.ends_with(suffix).then_some(path)
        }
    })
}

fn problem(info: &mut AgentInfo, path: &Path, error: impl ToString) {
    info.problems.push(Problem {
        path: path.to_string_lossy().into_owned(),
        error: error.to_string(),
    });
}

fn opencode(info: &mut AgentInfo, cwd: &Path, root: &Path, homes: &Homes) {
    let global = &homes.opencode;
    let config = global.join("opencode.jsonc");
    let config = if config.exists() {
        config
    } else {
        global.join("opencode.json")
    };
    if let Some(v) = json(info, &config)
        && let Some(servers_value) = v["mcp"]["servers"]
            .as_object()
            .map(|_| &v["mcp"]["servers"])
            .or_else(|| v["mcp"].as_object().map(|_| &v["mcp"]))
    {
        servers(info, "user", servers_value);
    }
    doc(info, "user", &global.join("AGENTS.md"));
    let mut dirs: Vec<&Path> = cwd
        .ancestors()
        .take_while(|d| d.starts_with(root))
        .collect();
    dirs.reverse();
    for dir in dirs {
        doc(info, "project", &dir.join("AGENTS.md"));
        doc(info, "project", &dir.join("opencode.json"));
        let nested = dir.join(".opencode/opencode.json");
        doc(info, "project", &nested);
    }
    skills(info, "user", &global.join("skills"));
    skills(info, "project", &root.join(".opencode/skills"));
}

fn antigravity(info: &mut AgentInfo, cwd: &Path, root: &Path, homes: &Homes) {
    let home = &homes.user;
    doc(info, "user", &home.join(".gemini/GEMINI.md"));
    let settings = homes.antigravity.join("settings.json");
    if let Some(v) = json(info, &settings)
        && let Some(servers_value) = v.get("mcpServers")
    {
        servers(info, "user", servers_value);
    }
    let mcp = home.join(".gemini/config/mcp_config.json");
    if let Some(v) = json(info, &mcp)
        && let Some(servers_value) = v.get("mcpServers").or_else(|| v.get("servers"))
    {
        servers(info, "user", servers_value);
    }
    let hooks_path = home.join(".gemini/config/hooks.json");
    if let Some(v) = json(info, &hooks_path) {
        for (name, entry) in v.as_object().into_iter().flatten() {
            for (event, groups) in entry.as_object().into_iter().flatten() {
                for group in groups.as_array().into_iter().flatten() {
                    let handlers = group["hooks"].as_array().map(Vec::as_slice).unwrap_or(&[]);
                    let direct = handlers.is_empty() && group["command"].is_string();
                    for hook in handlers.iter().chain(direct.then_some(group)) {
                        if let Some(command) = hook["command"].as_str() {
                            info.hooks.push(HookEntry {
                                scope: "user",
                                event: format!("{event} ({name})"),
                                command: command.to_string(),
                                orpheus: name == "orpheus",
                            });
                        }
                    }
                }
            }
        }
    }
    let mut dirs: Vec<&Path> = cwd
        .ancestors()
        .take_while(|d| d.starts_with(root))
        .collect();
    dirs.reverse();
    for dir in dirs {
        doc(info, "project", &dir.join("GEMINI.md"));
        doc(info, "project", &dir.join("AGENTS.md"));
        doc(info, "project", &dir.join(".agents/hooks.json"));
    }
    skills(
        info,
        "user",
        &home.join(".gemini/antigravity-cli/builtin/skills"),
    );
    skills(info, "project", &root.join(".agents/skills"));
}

/// `None` when there is no such file.
fn read(info: &mut AgentInfo, path: &Path) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) => {
            use std::io::ErrorKind::{NotADirectory, NotFound};
            if !matches!(e.kind(), NotFound | NotADirectory) {
                problem(info, path, e);
            }
            None
        }
    }
}

fn json(info: &mut AgentInfo, path: &Path) -> Option<Value> {
    let text = read(info, path)?;
    serde_json::from_str(&text)
        .map_err(|e| problem(info, path, e))
        .ok()
}

fn doc_of(scope: &'static str, path: &Path, content: String) -> Doc {
    Doc {
        scope,
        path: path.to_string_lossy().into_owned(),
        content,
    }
}

/// Adds a memory file, once: the home folder can also be an ancestor of `cwd`.
fn doc(info: &mut AgentInfo, scope: &'static str, path: &Path) {
    if info.memory.iter().any(|d| Path::new(&d.path) == path) {
        return;
    }
    if let Some(content) = read(info, path) {
        info.memory.push(doc_of(scope, path, content));
    }
}

fn markdown_files(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path.is_dir() {
                if depth > 0 {
                    walk(&path, depth - 1, out);
                }
            } else if path.extension().is_some_and(|e| e == "md") {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, 3, &mut out);
    out.sort();
    out
}

/// Folders with a `SKILL.md`, possibly grouped one level down.
fn skills(info: &mut AgentInfo, scope: &'static str, dir: &Path) {
    let mut paths: Vec<PathBuf> = markdown_files(dir)
        .into_iter()
        .filter(|p| p.file_name().is_some_and(|n| n == "SKILL.md"))
        .collect();
    paths.dedup();
    for path in paths {
        let Some(text) = read(info, &path) else {
            continue;
        };
        let folder = path.parent().and_then(Path::file_name).unwrap_or_default();
        let name =
            frontmatter(&text, "name").unwrap_or_else(|| folder.to_string_lossy().into_owned());
        info.skills.push(Skill {
            scope,
            name,
            description: frontmatter(&text, "description").unwrap_or_default(),
            path: path.to_string_lossy().into_owned(),
        });
    }
}

/// A top-level value of the YAML header, including folded blocks.
fn frontmatter(text: &str, key: &str) -> Option<String> {
    let mut lines = text.strip_prefix("---")?.lines().skip(1);
    let header = lines.by_ref().take_while(|l| l.trim_end() != "---");
    let mut header = header.peekable();
    while let Some(line) = header.next() {
        let Some(rest) = line.strip_prefix(key).and_then(|r| r.strip_prefix(':')) else {
            continue;
        };
        let mut value = rest.trim().to_string();
        if matches!(value.as_str(), "" | ">" | "|" | ">-" | "|-") {
            value.clear();
        }
        while let Some(next) = header.next_if(|l| l.starts_with([' ', '\t'])) {
            if !value.is_empty() {
                value.push(' ');
            }
            value.push_str(next.trim());
        }
        return Some(value.trim_matches(['"', '\'']).to_string());
    }
    None
}

fn permissions(info: &mut AgentInfo, scope: &'static str, path: String, settings: &Value) {
    let lines: Vec<String> = ["allow", "deny", "ask"]
        .iter()
        .flat_map(|list| {
            let rules = settings["permissions"][list].as_array();
            rules
                .into_iter()
                .flatten()
                .filter_map(move |r| Some(format!("{list}: {}", r.as_str()?)))
        })
        .collect();
    if !lines.is_empty() {
        info.rules.push(Doc {
            scope,
            path,
            content: lines.join("\n"),
        });
    }
}

/// Claude's settings and Codex's `hooks.json` and `config.toml` share this shape.
fn hooks(info: &mut AgentInfo, scope: &'static str, settings: &Value, orpheus: bool) {
    let Some(events) = settings["hooks"].as_object() else {
        return;
    };
    for (event, groups) in events {
        for group in groups.as_array().into_iter().flatten() {
            for hook in group["hooks"].as_array().into_iter().flatten() {
                let command = hook["command"]
                    .as_str()
                    .or_else(|| hook["type"].as_str())
                    .unwrap_or_default();
                info.hooks.push(HookEntry {
                    scope,
                    event: event.clone(),
                    command: command.to_string(),
                    orpheus,
                });
            }
        }
    }
}

/// Drops the parts of a URL that can carry credentials.
fn clean_url(url: &str) -> String {
    let url = url.split(['?', '#']).next().unwrap_or_default();
    match url.split_once("://") {
        Some((scheme, rest)) => {
            let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            let host = host.rsplit('@').next().unwrap_or_default();
            format!("{scheme}://{host}{path}")
        }
        None => url.to_string(),
    }
}

fn servers(info: &mut AgentInfo, scope: &'static str, servers: &Value) {
    for (name, server) in servers.as_object().into_iter().flatten() {
        let url = server["url"].as_str();
        let transport =
            server["type"]
                .as_str()
                .unwrap_or(if url.is_some() { "http" } else { "stdio" });
        let target = match url {
            Some(url) => clean_url(url),
            None => server["command"].as_str().unwrap_or_default().to_string(),
        };
        info.mcp.push(McpServer {
            scope,
            name: name.clone(),
            transport: transport.to_string(),
            target,
        });
    }
}

#[derive(Debug, PartialEq)]
pub struct Usage {
    pub used_tokens: u64,
    /// Only Codex records it.
    pub window_tokens: Option<u64>,
    pub model: Option<String>,
}

/// The context in use as of the last answer in a Claude or Codex transcript.
pub fn transcript_usage(path: &Path) -> Option<Usage> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    // Transcripts grow large and the answer is near the end.
    let mut size = 256 * 1024;
    loop {
        let start = len.saturating_sub(size);
        file.seek(SeekFrom::Start(start)).ok()?;
        let mut tail = Vec::new();
        file.read_to_end(&mut tail).ok()?;
        let tail = String::from_utf8_lossy(&tail);
        if let Some(usage) = last_usage(&tail) {
            return Some(usage);
        }
        if start == 0 {
            return None;
        }
        size *= 8;
    }
}

fn last_usage(text: &str) -> Option<Usage> {
    let mut lines = text
        .lines()
        .rev()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok());
    let mut usage = lines
        .by_ref()
        .find_map(|line| claude_usage(&line).or_else(|| codex_usage(&line)))?;
    // Codex names the model on the line that opens the turn.
    if usage.window_tokens.is_some() {
        usage.model = lines
            .find(|l| l["type"] == "turn_context")
            .and_then(|l| l["payload"]["model"].as_str().map(String::from));
    }
    Some(usage)
}

fn claude_usage(line: &Value) -> Option<Usage> {
    // Subagents have their own context.
    if line["type"] != "assistant" || line["isSidechain"] == true {
        return None;
    }
    let message = &line["message"];
    let usage = message["usage"].as_object()?;
    let used = [
        "input_tokens",
        "cache_read_input_tokens",
        "cache_creation_input_tokens",
    ]
    .iter()
    .filter_map(|k| usage.get(*k)?.as_u64())
    .sum();
    // Error messages written by Claude Code itself report no tokens.
    (used > 0).then(|| Usage {
        used_tokens: used,
        window_tokens: None,
        model: message["model"].as_str().map(String::from),
    })
}

fn codex_usage(line: &Value) -> Option<Usage> {
    let payload = &line["payload"];
    if payload["type"] != "token_count" {
        return None;
    }
    let info = &payload["info"];
    Some(Usage {
        // Codex's input already includes what came from the cache.
        used_tokens: info["last_token_usage"]["input_tokens"].as_u64()?,
        window_tokens: Some(info["model_context_window"].as_u64()?),
        model: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launch;
    use serde_json::json;

    struct Fixture {
        dir: tempfile::TempDir,
    }

    impl Fixture {
        fn new() -> Fixture {
            let f = Fixture {
                dir: tempfile::tempdir().unwrap(),
            };
            std::fs::create_dir_all(f.path("repo/.git")).unwrap();
            f
        }

        fn path(&self, rel: &str) -> PathBuf {
            self.dir.path().join(rel)
        }

        fn write(&self, rel: &str, content: &str) {
            let path = self.path(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, content).unwrap();
        }

        fn collect(&self, kind: &str, transcript: Option<&str>) -> AgentInfo {
            let agent: Agent = serde_json::from_value(json!({
                "id": "a", "kind": kind, "project": self.path("repo"),
                "cwd": self.path("repo/sub"), "state": "idle", "title": "",
                "last_message": "", "state_since": 0, "subagents": 0,
                "added": 0, "removed": 0,
                "transcript_path": transcript.map(|t| self.path(t)),
            }))
            .unwrap();
            let homes = Homes {
                user: self.path("home"),
                claude: self.path("home/.claude"),
                codex: self.path("home/.codex"),
                opencode: self.path("home/.config/opencode"),
                antigravity: self.path("home/.gemini/antigravity-cli"),
            };
            let orpheus = launch::claude_settings(Path::new("/x/orpheus"), true);
            let mut info = collect(&agent, &self.path("bots"), &homes, &orpheus);
            // The agent looks in every folder above its own, and the system's
            // temp folder may sit inside the home of whoever runs the tests.
            let ours = |d: &Doc| Path::new(&d.path).starts_with(self.dir.path());
            info.memory.retain(ours);
            info.rules.retain(ours);
            info
        }
    }

    #[test]
    fn reads_what_shapes_a_claude_agent() {
        let f = Fixture::new();
        f.write("home/.claude/CLAUDE.md", "user memory");
        f.write("repo/CLAUDE.md", "root memory");
        f.write("repo/sub/CLAUDE.md", "nested memory");
        f.write("repo/.claude/rules/style.md", "tabs");
        f.write(
            "repo/.claude/skills/ship/SKILL.md",
            "---\nname: ship\ndescription: >\n  Ships\n  the code\n---\nbody",
        );
        f.write(
            "repo/.mcp.json",
            r#"{"mcpServers":{
                "db":{"command":"db-mcp","args":["--key=s3cret"],"env":{"K":"s3cret"}},
                "web":{"type":"http","url":"https://u:s3cret@x.dev/mcp?k=s3cret",
                       "headers":{"Authorization":"s3cret"}}}}"#,
        );
        f.write(
            "repo/.claude/settings.json",
            r#"{"env":{"K":"s3cret"},"permissions":{"deny":["Read(.env)"]},
                "hooks":{"Stop":[{"hooks":[{"type":"command","command":"notify"}]}]}}"#,
        );
        let info = f.collect("claude", None);

        let memory: Vec<&str> = info.memory.iter().map(|d| d.content.as_str()).collect();
        assert_eq!(memory, ["user memory", "root memory", "nested memory"]);
        assert!(info.rules.iter().any(|d| d.content == "tabs"));
        assert!(info.rules.iter().any(|d| d.content == "deny: Read(.env)"));
        assert_eq!(info.skills[0].description, "Ships the code");
        assert!(info.mcp.iter().any(|s| s.target == "https://x.dev/mcp"));
        assert!(!serde_json::to_string(&info).unwrap().contains("s3cret"));
        assert!(
            info.hooks
                .iter()
                .any(|h| h.command == "notify" && !h.orpheus)
        );
        assert!(info.hooks.iter().any(|h| h.orpheus));
        assert!(info.problems.is_empty());
    }

    #[test]
    fn follows_the_transcript_to_the_account_folder() {
        let f = Fixture::new();
        f.write("account/CLAUDE.md", "account memory");
        let line = |tokens: u64, sidechain: bool| {
            json!({"type": "assistant", "isSidechain": sidechain, "message": {
                "model": "claude-haiku-4-5",
                "usage": {"input_tokens": 2, "cache_read_input_tokens": tokens,
                          "cache_creation_input_tokens": 3, "output_tokens": 9}}})
        };
        f.write(
            "account/projects/p/s.jsonl",
            &format!("{}\n{}\n{{cut", line(100, false), line(900, true)),
        );
        let info = f.collect("claude", Some("account/projects/p/s.jsonl"));
        assert_eq!(info.memory[0].content, "account memory");
        let context = info.context.unwrap();
        assert_eq!((context.used_tokens, context.window_tokens), (105, 200_000));
    }

    #[test]
    fn reads_a_codex_agent() {
        let f = Fixture::new();
        f.write("home/.codex/AGENTS.md", "codex memory");
        f.write(
            "home/.codex/config.toml",
            "sandbox_mode = \"read-only\"\n[mcp_servers.db]\ncommand = \"db\"\nenv = { K = \"s3cret\" }\n",
        );
        f.write(
            "home/.codex/sessions/2026/01/02/rollout-x-s1.jsonl",
            concat!(
                r#"{"type":"turn_context","payload":{"model":"gpt-x"}}"#,
                "\n",
                r#"{"type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":50},"model_context_window":1000}}}"#,
            ),
        );
        let info = f.collect(
            "codex",
            Some("home/.codex/sessions/2026/01/02/rollout-x-s1.jsonl"),
        );
        assert_eq!(info.memory[0].content, "codex memory");
        assert_eq!(info.mcp[0].target, "db");
        assert!(!serde_json::to_string(&info).unwrap().contains("s3cret"));
        let context = info.context.unwrap();
        assert_eq!((context.used_tokens, context.window_tokens), (50, 1000));
        assert_eq!(context.model.as_deref(), Some("gpt-x"));
    }

    #[test]
    fn reports_broken_files_and_carries_on() {
        let f = Fixture::new();
        f.write("repo/.mcp.json", "{");
        f.write("repo/CLAUDE.md", "memory");
        let info = f.collect("claude", None);
        assert_eq!(info.problems.len(), 1);
        assert_eq!(info.memory.len(), 1);
    }
}
