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

/// The language of the interface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    /// Follows the system's language.
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "en")]
    En,
    #[serde(rename = "pt-BR")]
    PtBr,
}

/// Cheaper choices and tighter limits, to spend fewer tokens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saving {
    /// New tasks save tokens unless told otherwise, and the limits apply to all.
    pub enabled: bool,
    pub claude: AgentDefaults,
    pub codex: AgentDefaults,
    pub opencode: AgentDefaults,
    pub antigravity: AgentDefaults,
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
            // The cheapest Codex model in the price table.
            codex: low(Some("gpt-6-luna")),
            opencode: AgentDefaults::default(),
            antigravity: low(None),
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
            AgentKind::OpenCode => self.opencode.clone(),
            AgentKind::Antigravity => self.antigravity.clone(),
            AgentKind::Shell => AgentDefaults::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub default_agent: AgentKind,
    pub claude: AgentDefaults,
    pub codex: AgentDefaults,
    pub opencode: AgentDefaults,
    pub antigravity: AgentDefaults,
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
    pub editor: Editor,
    /// Claude's `Explore` subagent, which it hands searches to, runs on Haiku
    /// instead of the model of the task.
    pub cheap_explore: bool,
    /// The name shown for a project, by its path, when the person renamed it.
    /// The folder keeps its name; only Orpheus shows another.
    pub project_names: BTreeMap<String, String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: Language::default(),
            default_agent: AgentKind::Claude,
            claude: AgentDefaults::default(),
            codex: AgentDefaults::default(),
            opencode: AgentDefaults::default(),
            antigravity: AgentDefaults::default(),
            notifications: Notifications::default(),
            shortcuts: BTreeMap::new(),
            worktrees_dir: None,
            prices: BTreeMap::new(),
            saving: Saving::default(),
            auto_fix: AutoFix::default(),
            workers: Workers::default(),
            editor: Editor::default(),
            cheap_explore: true,
            project_names: BTreeMap::new(),
        }
    }
}

/// Editing a task's files by hand.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Editor {
    /// Command that opens a folder in the user's editor, such as `zed` or
    /// `code -n`. Empty: the first editor found.
    pub open_command: Option<String>,
    /// A web editor server to run in place of the downloaded one.
    pub server_path: Option<String>,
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

/// How long a worker may not move before its coordinator hears about it, and
/// what it runs on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Workers {
    pub waiting_minutes: u32,
    pub quiet_minutes: u32,
    /// The model and effort of a worker. What is empty here is the same as for any task.
    pub claude: AgentDefaults,
    pub codex: AgentDefaults,
}

impl Default for Workers {
    fn default() -> Self {
        Workers {
            waiting_minutes: 10,
            quiet_minutes: 30,
            // A worker has one narrow task; the coordinator does the thinking.
            claude: AgentDefaults {
                model: Some("sonnet".into()),
                effort: None,
            },
            codex: AgentDefaults {
                model: None,
                effort: Some("medium".into()),
            },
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
    /// What a worker of `kind` starts with: its own choice, else the one for any task.
    pub fn worker_defaults_for(&self, kind: AgentKind) -> AgentDefaults {
        let general = self.defaults_for(kind);
        let own = match kind {
            AgentKind::Claude => &self.workers.claude,
            AgentKind::Codex => &self.workers.codex,
            _ => return general,
        };
        AgentDefaults {
            model: own.model.clone().or(general.model),
            effort: own.effort.clone().or(general.effort),
        }
    }

    pub fn defaults_for(&self, kind: AgentKind) -> AgentDefaults {
        match kind {
            AgentKind::Claude => self.claude.clone(),
            AgentKind::Codex => self.codex.clone(),
            AgentKind::OpenCode => self.opencode.clone(),
            AgentKind::Antigravity => self.antigravity.clone(),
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
            &mut self.opencode,
            &mut self.antigravity,
            &mut self.saving.claude,
            &mut self.saving.codex,
            &mut self.saving.opencode,
            &mut self.saving.antigravity,
            &mut self.workers.claude,
            &mut self.workers.codex,
        ] {
            agent.model = text(&agent.model);
            agent.effort = text(&agent.effort);
        }
        // A blank name is the folder's own name again.
        self.project_names = std::mem::take(&mut self.project_names)
            .into_iter()
            .filter_map(|(path, name)| {
                Some((path, name.trim().to_string())).filter(|(_, n)| !n.is_empty())
            })
            .collect();
        self.worktrees_dir = text(&self.worktrees_dir);
        self.editor.open_command = text(&self.editor.open_command);
        self.editor.server_path = text(&self.editor.server_path);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_project_name_goes_back_to_the_folders_own() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = Settings::default();
        settings
            .project_names
            .insert("/a".into(), "  Alpha ".into());
        settings.project_names.insert("/b".into(), "   ".into());
        let saved = settings.save(dir.path()).unwrap();
        assert_eq!(
            saved.project_names.get("/a").map(String::as_str),
            Some("Alpha")
        );
        assert!(!saved.project_names.contains_key("/b"));
        assert_eq!(
            Settings::load(dir.path()).project_names,
            saved.project_names
        );
    }

    #[test]
    fn settings_saved_before_the_editor_existed_still_load() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), r#"{"default_agent":"codex"}"#).unwrap();
        let settings = Settings::load(dir.path());
        assert_eq!(settings.default_agent, AgentKind::Codex);
        assert_eq!(settings.editor, Editor::default());
    }

    #[test]
    fn saving_tokens_picks_a_cheap_model_and_low_effort_for_claude_and_codex() {
        let saving = Saving::default();
        for (kind, model) in [
            (AgentKind::Claude, "haiku"),
            (AgentKind::Codex, "gpt-6-luna"),
        ] {
            let choice = saving.choice_for(kind);
            assert_eq!(choice.model.as_deref(), Some(model), "{kind:?}");
            assert_eq!(choice.effort.as_deref(), Some("low"), "{kind:?}");
        }
    }

    #[test]
    fn a_worker_starts_on_its_own_choice_and_falls_back_to_the_general_one() {
        let mut settings = Settings::default();
        settings.claude.effort = Some("high".into());
        // The model is the worker's own; the effort it doesn't set comes from the general one.
        let claude = settings.worker_defaults_for(AgentKind::Claude);
        assert_eq!(claude.model.as_deref(), Some("sonnet"));
        assert_eq!(claude.effort.as_deref(), Some("high"));
        assert_eq!(
            settings.defaults_for(AgentKind::Claude).model,
            None,
            "a task of its own is not changed"
        );
        settings.workers.claude.model = None;
        assert_eq!(settings.worker_defaults_for(AgentKind::Claude).model, None);
        // Agents with no worker setting use the general one.
        settings.opencode.model = Some("x".into());
        assert_eq!(
            settings.worker_defaults_for(AgentKind::OpenCode),
            settings.defaults_for(AgentKind::OpenCode)
        );
    }

    #[test]
    fn the_language_follows_the_system_until_one_is_chosen() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), r#"{"default_agent":"codex"}"#).unwrap();
        let mut settings = Settings::load(dir.path());
        assert_eq!(settings.language, Language::Auto);

        settings.language = Language::PtBr;
        settings.save(dir.path()).unwrap();
        let json = std::fs::read_to_string(dir.path().join(FILE)).unwrap();
        assert!(json.contains(r#""language": "pt-BR""#));
        assert_eq!(Settings::load(dir.path()).language, Language::PtBr);
    }

    #[test]
    fn blank_editor_values_are_dropped_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = Settings::default();
        settings.editor.open_command = Some("  zed  ".into());
        settings.editor.server_path = Some("   ".into());
        let saved = settings.save(dir.path()).unwrap();
        assert_eq!(saved.editor.open_command.as_deref(), Some("zed"));
        assert_eq!(saved.editor.server_path, None);
    }
}
