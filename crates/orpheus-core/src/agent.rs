use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Claude,
    Codex,
    Shell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentState {
    Starting,
    NeedsYou,
    Working,
    Done,
    Idle,
    Exited,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub kind: AgentKind,
    pub bot: Option<String>,
    /// Root of the project the agent belongs to.
    pub project: String,
    /// Directory the process runs in (the worktree, when there is one).
    pub cwd: String,
    pub branch: Option<String>,
    pub worktree: Option<String>,
    /// Commit the diff is computed from.
    pub base: Option<String>,
    pub state: AgentState,
    pub title: String,
    pub last_message: String,
    pub state_since: u64,
    pub session_id: Option<String>,
    pub subagents: u32,
    pub added: u32,
    pub removed: u32,
    pub waiting_on: Option<String>,
    pub exit_code: Option<u32>,
    #[serde(default)]
    pub created_at: u64,
    /// Branch the worktree was created from; local merges go into it.
    #[serde(default)]
    pub base_branch: Option<String>,
    #[serde(default)]
    pub question: Option<crate::question::Question>,
    /// What the process was started with, so a resume uses the same.
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    /// Where the program records the conversation, as its hooks report it.
    #[serde(default)]
    pub transcript_path: Option<String>,
    #[serde(default)]
    pub spend: crate::spend::Spend,
    /// `spend` added up at today's prices, filled in by the hub.
    #[serde(default)]
    pub total: crate::spend::Sum,
    /// Started in token saving mode.
    #[serde(default)]
    pub saving: bool,
    /// Shared by the agents competing on the same task.
    #[serde(default)]
    pub race: Option<String>,
}
