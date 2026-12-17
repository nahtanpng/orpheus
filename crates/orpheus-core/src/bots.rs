//! Bots: one folder per bot, in the same format as Orca.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::agent::AgentKind;

#[derive(Debug, Clone, Deserialize)]
struct BotFile {
    #[serde(default)]
    agent: Option<String>,
    #[serde(default)]
    avatar: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    effort: Option<String>,
    #[serde(default)]
    role: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bot {
    pub name: String,
    pub agent: AgentKind,
    pub avatar: Option<String>,
    pub role: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub dir: String,
    pub soul: String,
    pub memory: String,
}

/// The name becomes a path on disk, so only letters, numbers, `-` and `_` are accepted.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name.len() <= 40
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

pub fn load(root: &Path, name: &str) -> Result<Bot> {
    if !valid_name(name) {
        bail!("invalid bot name: {name}");
    }
    let dir: PathBuf = root.join(name);
    let json = std::fs::read_to_string(dir.join("bot.json"))
        .with_context(|| format!("bot '{name}' not found in {}", root.display()))?;
    let file: BotFile = serde_json::from_str(&json)?;
    let agent = match file.agent.as_deref() {
        Some("codex") => AgentKind::Codex,
        Some("opencode") => AgentKind::OpenCode,
        Some("antigravity") => AgentKind::Antigravity,
        _ => AgentKind::Claude,
    };
    let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap_or_default();
    Ok(Bot {
        name: name.to_string(),
        agent,
        avatar: file.avatar,
        role: file.role,
        model: file.model,
        effort: file.effort,
        soul: read("SOUL.md"),
        memory: read("MEMORY.md"),
        dir: dir.to_string_lossy().into_owned(),
    })
}

pub fn list(root: &Path) -> Vec<Bot> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut bots: Vec<Bot> = entries
        .flatten()
        .filter_map(|e| load(root, e.file_name().to_str()?).ok())
        .collect();
    bots.sort_by(|a, b| a.name.cmp(&b.name));
    bots
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BotSpec {
    pub name: String,
    #[serde(default)]
    pub role: String,
    pub agent: AgentKind,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
}

/// Creates or updates `bot.json`, preserving fields Orpheus doesn't use.
pub fn save(root: &Path, spec: &BotSpec, create: bool) -> Result<()> {
    if !valid_name(&spec.name) {
        bail!("invalid name: use unaccented letters, numbers, - and _");
    }
    if spec.agent == AgentKind::Shell {
        bail!("a bot needs an agent");
    }
    let dir = root.join(&spec.name);
    if create && dir.exists() {
        bail!("a bot named {} already exists", spec.name);
    }
    if !create && !dir.join("bot.json").exists() {
        bail!("bot '{}' not found", spec.name);
    }
    std::fs::create_dir_all(dir.join("memory"))?;
    let mut json: serde_json::Value = std::fs::read_to_string(dir.join("bot.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::json!({}));
    let text = |v: &Option<String>| {
        v.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
    };
    json["name"] = spec.name.clone().into();
    json["agent"] = serde_json::to_value(spec.agent)?;
    json["role"] = spec.role.trim().into();
    json["model"] = text(&spec.model).into();
    json["effort"] = text(&spec.effort).into();
    json["avatar"] = text(&spec.avatar).into();
    std::fs::write(dir.join("bot.json"), serde_json::to_vec_pretty(&json)?)?;
    if create {
        let soul = format!(
            "# {}\n\n{}\n\n## How I work\n\n",
            spec.name,
            spec.role.trim()
        );
        std::fs::write(dir.join("SOUL.md"), soul)?;
        std::fs::write(dir.join("MEMORY.md"), "# Memory\n")?;
    }
    Ok(())
}

pub fn save_doc(root: &Path, name: &str, file: &str, content: &str) -> Result<()> {
    if !valid_name(name) || !["SOUL.md", "MEMORY.md"].contains(&file) {
        bail!("invalid bot file");
    }
    let dir = root.join(name);
    if !dir.join("bot.json").exists() {
        bail!("bot '{name}' not found");
    }
    std::fs::write(dir.join(file), content)?;
    Ok(())
}

/// Moves the folder to the trash instead of deleting: a bot's memory is hard to rebuild.
pub fn remove(root: &Path, trash: &Path, name: &str) -> Result<()> {
    if !valid_name(name) {
        bail!("invalid bot name: {name}");
    }
    std::fs::create_dir_all(trash)?;
    std::fs::rename(
        root.join(name),
        trash.join(format!("{name}-{}", crate::now_ms())),
    )
    .with_context(|| format!("deleting bot {name}"))
}

impl Bot {
    pub fn system_prompt(&self) -> String {
        format!(
            "{}\n\n# Memory\n{}\n\nYour memory folder is {}/memory.\n",
            self.soul.trim(),
            self.memory.trim(),
            self.dir
        )
    }
}
