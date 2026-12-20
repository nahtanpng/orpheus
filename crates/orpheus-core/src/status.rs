//! State machine fed by the agents' hooks.

use serde::{Deserialize, Serialize};

use crate::agent::{Agent, AgentState};

/// Subset of the hooks JSON that Orpheus cares about.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct HookEvent {
    #[serde(default)]
    pub hook_event_name: String,
    #[serde(default)]
    pub tool_name: Option<String>,
    #[serde(default)]
    pub tool_input: serde_json::Value,
    #[serde(default)]
    pub notification_type: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub session_id: Option<String>,
    #[serde(default)]
    pub transcript_path: Option<String>,
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub last_assistant_message: Option<String>,
}

/// Tools that stop the agent until the user answers.
const ASKS_USER: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];

pub fn apply(agent: &mut Agent, ev: &HookEvent) {
    use AgentState::*;
    if agent.state == Exited {
        return;
    }
    if let Some(s) = &ev.session_id {
        agent.session_id = Some(s.clone());
    }
    if let Some(p) = &ev.transcript_path {
        agent.transcript_path = Some(p.clone());
    }
    match ev.hook_event_name.as_str() {
        "SessionStart" => {
            if agent.state == Starting {
                agent.state = Idle;
            }
        }
        "UserPromptSubmit" => {
            agent.state = Working;
            if agent.title.is_empty()
                && let Some(p) = &ev.prompt
            {
                agent.title = first_line(p, 80);
            }
        }
        "PreToolUse" => {
            let asks = ev
                .tool_name
                .as_deref()
                .is_some_and(|t| ASKS_USER.contains(&t));
            agent.state = if asks { NeedsYou } else { Working };
        }
        "PostToolUse" | "PostToolUseFailure" => agent.state = Working,
        "PermissionRequest" => {
            agent.state = NeedsYou;
            if let Some(t) = &ev.tool_name {
                agent.last_message = format!("Asks permission to use {t}");
            }
        }
        "Notification" => {
            // "idle_prompt" arrives after Stop and asks for nothing new.
            let asks = matches!(
                ev.notification_type.as_deref(),
                Some("permission_prompt" | "elicitation_dialog")
            );
            if asks {
                agent.state = NeedsYou;
                if let Some(m) = &ev.message {
                    agent.last_message = first_line(m, 200);
                }
            }
        }
        "Stop" | "agent-turn-complete" => {
            agent.state = Done;
            if let Some(m) = &ev.last_assistant_message {
                agent.last_message = first_line(m, 200);
            }
        }
        "Interrupt" => agent.state = Idle,
        "SubagentStart" => agent.subagents += 1,
        "SubagentStop" => agent.subagents = agent.subagents.saturating_sub(1),
        _ => {}
    }
}

pub fn first_line(text: &str, max: usize) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    if line.chars().count() <= max {
        line.to_string()
    } else {
        let mut s: String = line.chars().take(max - 1).collect();
        s.push('…');
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::AgentKind;

    fn agent() -> Agent {
        Agent {
            id: "a".into(),
            kind: AgentKind::Claude,
            bot: None,
            project: "/p".into(),
            cwd: "/p".into(),
            branch: None,
            worktree: None,
            base: None,
            state: AgentState::Starting,
            title: String::new(),
            last_message: String::new(),
            state_since: 0,
            session_id: None,
            subagents: 0,
            added: 0,
            removed: 0,
            waiting_on: None,
            exit_code: None,
            created_at: 0,
            base_branch: None,
            question: None,
            model: None,
            effort: None,
            transcript_path: None,
            spend: Default::default(),
            total: Default::default(),
            saving: false,
            race: None,
            parent: None,
            coordinator: false,
            report: None,
            silent_stops: 0,
            context_percent: None,
            setup: None,
            stuck_warned: false,
            auto_fix: false,
            auto_rounds: 0,
            auto_pr: None,
            automation: None,
            issue: None,
            pr_sent: Vec::new(),
        }
    }

    fn ev(name: &str) -> HookEvent {
        HookEvent {
            hook_event_name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn follows_a_full_turn() {
        use AgentState::*;
        let mut a = agent();
        let mut step = |e: HookEvent| {
            apply(&mut a, &e);
            a.state
        };
        assert_eq!(step(ev("SessionStart")), Idle);
        assert_eq!(step(ev("UserPromptSubmit")), Working);
        assert_eq!(step(ev("PreToolUse")), Working);
        assert_eq!(step(ev("PermissionRequest")), NeedsYou);
        assert_eq!(step(ev("PostToolUse")), Working);
        assert_eq!(step(ev("Stop")), Done);
        let idle = HookEvent {
            notification_type: Some("idle_prompt".into()),
            ..ev("Notification")
        };
        assert_eq!(step(idle), Done);
    }

    #[test]
    fn question_tools_need_the_user() {
        let mut a = agent();
        let e = HookEvent {
            tool_name: Some("AskUserQuestion".into()),
            ..ev("PreToolUse")
        };
        apply(&mut a, &e);
        assert_eq!(a.state, AgentState::NeedsYou);
    }

    #[test]
    fn exited_agents_ignore_late_hooks() {
        let mut a = agent();
        a.state = AgentState::Exited;
        apply(&mut a, &ev("Stop"));
        assert_eq!(a.state, AgentState::Exited);
    }

    #[test]
    fn remembers_the_transcript() {
        let mut a = agent();
        let e = HookEvent {
            transcript_path: Some("/t.jsonl".into()),
            ..ev("SessionStart")
        };
        apply(&mut a, &e);
        apply(&mut a, &ev("Stop"));
        assert_eq!(a.transcript_path.as_deref(), Some("/t.jsonl"));
    }

    #[test]
    fn counts_subagents() {
        let mut a = agent();
        apply(&mut a, &ev("SubagentStart"));
        apply(&mut a, &ev("SubagentStop"));
        apply(&mut a, &ev("SubagentStop"));
        assert_eq!(a.subagents, 0);
    }
}
