//! User preferences, kept in `settings.json` next to the database.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::agent::AgentKind;
use crate::prices::Price;

const FILE: &str = "settings.json";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AgentDefaults {
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notifications {
    pub needs_you: bool,
    pub done: bool,
}

impl Default for Notifications {
    fn default() -> Self {
        Notifications {
            needs_you: true,
            done: false,
        }
    }
}

/// Cheaper choices and tighter limits, to spend fewer tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saving {
    /// New tasks save tokens unless told otherwise, and the limits apply to all.
    pub enabled: bool,
    pub claude: AgentDefaults,
    pub codex: AgentDefaults,
    pub max_thread_messages: usize,
    pub max_live_agents: usize,
    /// Asks for short answers in the system prompt.
    pub brief: bool,
}

impl Default for Saving {
    fn default() -> Self {
        let low = |model: Option<&str>| AgentDefaults {
            model: model.map(String::from),
            effort: Some("low".into()),
        };
        Saving {
            enabled: false,
            claude: low(Some("haiku")),
            codex: low(None),
            max_thread_messages: 10,
            max_live_agents: 4,
            brief: true,
        }
    }
}

impl Saving {
    pub fn choice_for(&self, kind: AgentKind) -> AgentDefaults {
        match kind {
            AgentKind::Claude => self.claude.clone(),
            AgentKind::Codex => self.codex.clone(),
            AgentKind::Shell => AgentDefaults::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub default_agent: AgentKind,
    pub claude: AgentDefaults,
    pub codex: AgentDefaults,
    pub notifications: Notifications,
    /// Action to key combination; a missing action keeps the interface default.
    pub shortcuts: BTreeMap<String, String>,
    /// Where new worktrees are created, instead of `~/.orpheus/worktrees`.
    pub worktrees_dir: Option<String>,
    /// Model to price, over the built-in list.
    pub prices: BTreeMap<String, Price>,
    pub saving: Saving,
    pub auto_fix: AutoFix,
    pub workers: Workers,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            default_agent: AgentKind::Claude,
            claude: AgentDefaults::default(),
            codex: AgentDefaults::default(),
            notifications: Notifications::default(),
            shortcuts: BTreeMap::new(),
            worktrees_dir: None,
            prices: BTreeMap::new(),
            saving: Saving::default(),
            auto_fix: AutoFix::default(),
            workers: Workers::default(),
        }
    }
}

/// Sending a pull request's failures to its agent without being asked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoFix {
    /// On for new tasks with a worktree.
    pub enabled: bool,
    /// How often GitHub is asked.
    pub minutes: u32,
}

impl Default for AutoFix {
    fn default() -> Self {
        AutoFix {
            enabled: false,
            minutes: 3,
        }
    }
}

impl AutoFix {
    pub fn seconds(&self) -> u32 {
        self.minutes.clamp(1, 24 * 60) * 60
    }
}

/// How long a worker may not move before its coordinator hears about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Workers {
    pub waiting_minutes: u32,
    pub quiet_minutes: u32,
}

impl Default for Workers {
    fn default() -> Self {
        Workers {
            waiting_minutes: 10,
            quiet_minutes: 30,
        }
    }
}

fn text(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

impl Settings {
    pub fn defaults_for(&self, kind: AgentKind) -> AgentDefaults {
        match kind {
            AgentKind::Claude => self.claude.clone(),
            AgentKind::Codex => self.codex.clone(),
            AgentKind::Shell => AgentDefaults::default(),
        }
    }

    /// A missing or unreadable file means the defaults.
    pub fn load(data_dir: &Path) -> Settings {
        let Ok(json) = std::fs::read_to_string(data_dir.join(FILE)) else {
            return Settings::default();
        };
        serde_json::from_str(&json).unwrap_or_else(|e| {
            eprintln!("orpheus: ignoring {FILE}: {e}");
            Settings::default()
        })
    }

    /// Trims blank values and checks the worktrees folder before writing.
    pub fn save(mut self, data_dir: &Path) -> Result<Settings> {
        for agent in [
            &mut self.claude,
            &mut self.codex,
            &mut self.saving.claude,
            &mut self.saving.codex,
        ] {
            agent.model = text(&agent.model);
            agent.effort = text(&agent.effort);
        }
        self.worktrees_dir = text(&self.worktrees_dir);
        if let Some(dir) = &self.worktrees_dir {
            ensure!(
                Path::new(dir).is_absolute(),
                "the worktrees folder must be an absolute path"
            );
            std::fs::create_dir_all(dir).with_context(|| format!("creating {dir}"))?;
        }
        ensure!(
            self.saving.max_thread_messages >= 2,
            "a conversation needs at least 2 messages"
        );
        ensure!(self.saving.max_live_agents >= 1, "allow at least 1 agent");
        ensure!(
            self.prices
                .values()
                .flat_map(|p| [p.input, p.output, p.cache_read, p.cache_write])
                .all(|v| v.is_finite() && v >= 0.0),
            "prices can't be negative"
        );
        std::fs::write(data_dir.join(FILE), serde_json::to_vec_pretty(&self)?)
            .context("saving the settings")?;
        Ok(self)
    }
}
