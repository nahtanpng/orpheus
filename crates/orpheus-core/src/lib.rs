//! Orpheus core: everything that is not interface.

pub mod agent;
pub mod ai_info;
pub mod automations;
pub mod bots;
pub mod chat;
pub mod client;
pub mod daemon;
pub mod git_diff;
pub mod github;
pub mod hooks_server;
pub mod hub;
pub mod launch;
pub mod merge;
pub mod messages;
pub mod models;
mod naming;
pub mod platform;
pub mod prices;
pub mod project_config;
pub mod pty;
pub mod question;
pub mod rpc;
pub mod settings;
pub mod spend;
pub mod status;
pub mod status_line;
pub mod store;
#[doc(hidden)]
pub mod test_support;
pub mod tools;
pub mod usage;
pub mod worktree;

pub use agent::{Agent, AgentKind, AgentState};
pub use hub::{
    Config, CreateAgent, Hub, HubEvent, ProjectTerminal, RaceRequest, Runner, WorkerRequest,
};

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
