//! Sending a pull request's failures to its agent without being asked.

use std::sync::Arc;

use anyhow::Result;

use super::{Hub, is_free};
use crate::agent::{Agent, AgentKind};
use crate::github::{Fix, next_fix};

/// Then the user is told, so a failure nobody can fix doesn't spend forever.
const MAX_ROUNDS: u32 = 3;

impl Hub {
    pub fn set_auto_fix(self: &Arc<Self>, id: &str, on: bool) -> Result<()> {
        self.agent(id)?;
        self.update(id, |a| {
            a.auto_fix = on;
            a.auto_rounds = 0;
        });
        Ok(())
    }

    /// One look at the pull request of each task that asked for it and is free.
    pub fn run_auto_fix(self: &Arc<Self>) {
        // The previous round may still be waiting for GitHub.
        let Ok(_one) = self.fixing.try_lock() else {
            return;
        };
        let waiting = |a: &Agent| {
            a.auto_fix
                && a.kind != AgentKind::Shell
                && a.worktree.is_some()
                && a.setup.is_none()
                && a.question.is_none()
                && is_free(a.state)
        };
        for agent in self.agents().into_iter().filter(waiting) {
            if let Err(e) = self.fix_one(&agent) {
                eprintln!("orpheus: auto-fixing {}: {e:#}", agent.id);
            }
        }
    }

    fn fix_one(self: &Arc<Self>, agent: &Agent) -> Result<()> {
        let id = &agent.id;
        let Some(status) = self.pr_status(id)? else {
            // It was merged or closed.
            if agent.auto_pr.is_some() {
                self.update(id, |a| (a.auto_fix, a.auto_pr) = (false, None));
            }
            return Ok(());
        };
        // Each pull request has its own rounds.
        let rounds = if agent.auto_pr == Some(status.number) {
            agent.auto_rounds
        } else {
            0
        };
        let number = status.number;
        self.update(id, |a| (a.auto_pr, a.auto_rounds) = (Some(number), rounds));
        match next_fix(&status) {
            Fix::Wait => {}
            Fix::Send(_) if rounds >= MAX_ROUNDS => self.update(id, |a| {
                a.auto_fix = false;
                a.last_message = format!(
                    "Auto-fix stopped after {MAX_ROUNDS} rounds: look at pull request #{number}"
                );
            }),
            Fix::Send(keys) => {
                self.send_pr_feedback(id, &keys)?;
                self.update(id, |a| {
                    a.auto_rounds += 1;
                    a.last_message = format!("Auto-fix sent what pull request #{number} needs");
                });
            }
        }
        Ok(())
    }
}
