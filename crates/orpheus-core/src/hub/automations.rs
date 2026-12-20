//! Running the automations that are due.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use super::{CreateAgent, Hub, is_free};
use crate::agent::AgentState;
use crate::automations::{Automation, Run, RunStatus, next_after};
use crate::{now_ms, project_config};

const PRECHECK_WAIT: Duration = Duration::from_secs(60);
const RUNS_SHOWN: u32 = 20;

/// An automation as the screen shows it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scheduled {
    #[serde(flatten)]
    pub automation: Automation,
    pub next_run_at: Option<u64>,
    pub last_run: Option<Run>,
}

impl Hub {
    pub fn automations(&self) -> Result<Vec<Scheduled>> {
        let store = self.store.lock().unwrap();
        let now = now_ms();
        let mut list = Vec::new();
        for automation in store.automations()? {
            list.push(Scheduled {
                next_run_at: automation
                    .enabled
                    .then(|| next_after(&automation.schedule, now).ok())
                    .flatten(),
                last_run: store.runs(&automation.id, 1)?.pop(),
                automation,
            });
        }
        Ok(list)
    }

    pub fn automation_runs(&self, id: &str) -> Result<Vec<Run>> {
        self.store.lock().unwrap().runs(id, RUNS_SHOWN)
    }

    /// Creates it when it has no id.
    pub fn save_automation(&self, mut automation: Automation) -> Result<Automation> {
        automation.check()?;
        automation.project = self.add_project(&automation.project)?;
        if automation.id.is_empty() {
            automation.id = uuid::Uuid::new_v4().to_string();
        } else {
            automation.last_run_at = self.automation(&automation.id)?.last_run_at;
        }
        automation.since = now_ms();
        self.store.lock().unwrap().save_automation(&automation)?;
        Ok(automation)
    }

    pub fn delete_automation(&self, id: &str) -> Result<()> {
        self.store.lock().unwrap().delete_automation(id)
    }

    fn automation(&self, id: &str) -> Result<Automation> {
        self.store
            .lock()
            .unwrap()
            .automations()?
            .into_iter()
            .find(|a| a.id == id)
            .context("that automation no longer exists")
    }

    /// Now, whatever the schedule and without the precheck.
    pub fn run_automation(self: &Arc<Self>, id: &str) -> Result<Run> {
        let _one = self.automating.lock().unwrap();
        self.launch_automation(self.automation(id)?, false)
    }

    pub fn run_due_automations(self: &Arc<Self>, now: u64) {
        // A slow precheck may still be going from the previous round.
        let Ok(_one) = self.automating.try_lock() else {
            return;
        };
        let list = self.store.lock().unwrap().automations();
        for automation in list.unwrap_or_default() {
            if automation.due(now)
                && let Err(e) = self.launch_automation(automation, true)
            {
                eprintln!("orpheus: running an automation: {e:#}");
            }
        }
    }

    fn launch_automation(self: &Arc<Self>, mut a: Automation, precheck: bool) -> Result<Run> {
        let now = now_ms();
        // Recorded first, so it can't start twice.
        a.last_run_at = Some(now);
        self.store.lock().unwrap().save_automation(&a)?;
        let mut run = Run {
            automation: a.id.clone(),
            at: now,
            status: RunStatus::Ran,
            agent: None,
            detail: String::new(),
        };
        match self.start_run(&a, precheck, now) {
            Ok(Ok(agent)) => run.agent = Some(agent),
            Ok(Err((status, detail))) => (run.status, run.detail) = (status, detail),
            Err(e) => (run.status, run.detail) = (RunStatus::Failed, format!("{e:#}")),
        }
        self.store.lock().unwrap().add_run(&run)?;
        Ok(run)
    }

    /// The window of the plan the automation's agent runs on, if it is almost used up.
    fn plan_nearly_out(&self, a: &Automation, now: u64) -> Option<crate::usage::Window> {
        let kind = match &a.bot {
            Some(name) => crate::bots::load(&self.config.bots_dir, name).ok()?.agent,
            None => a.kind.unwrap_or(self.settings().default_agent),
        };
        self.limits.lock().unwrap().nearly_out(kind, now)
    }

    /// The new agent, or why the run was skipped.
    fn start_run(
        self: &Arc<Self>,
        a: &Automation,
        precheck: bool,
        now: u64,
    ) -> Result<std::result::Result<String, (RunStatus, String)>> {
        let skip = |status, detail: String| Ok(Err((status, detail)));
        let previous = self
            .automation_runs(&a.id)?
            .into_iter()
            .find_map(|r| r.agent)
            .and_then(|id| self.agent(&id).ok())
            .filter(|p| p.state != AgentState::Exited);
        if let Some(p) = &previous
            && !is_free(p.state)
        {
            return skip(RunStatus::SkippedRunning, String::new());
        }
        // A run that would hit the plan limit only stops half way and spends what is left.
        if precheck && let Some(window) = self.plan_nearly_out(a, now) {
            return skip(
                RunStatus::SkippedPlan,
                format!("{} at {:.0}%", window.label, window.used_percent),
            );
        }
        if precheck && let Some(command) = a.precheck.as_deref().filter(|c| !c.trim().is_empty()) {
            if !Path::new(&a.project).is_dir() {
                bail!("the folder {} no longer exists", a.project);
            }
            if let Err(e) = project_config::run(command, Path::new(&a.project), PRECHECK_WAIT) {
                return skip(RunStatus::SkippedPrecheck, format!("{e:#}"));
            }
        }
        // A finished run makes room for the next; its card stays and can be resumed.
        if let Some(p) = previous {
            self.kill_agent(&p.id);
            self.wait_exit(&p.id);
        }
        if self.running() >= self.max_live_agents() {
            return skip(RunStatus::SkippedLimit, String::new());
        }
        let agent = self.create_agent(CreateAgent {
            project: a.project.clone(),
            kind: a.kind,
            bot: a.bot.clone(),
            model: a.model.clone(),
            effort: a.effort.clone(),
            saving: a.saving,
            prompt: a.prompt.clone(),
            worktree: a.worktree,
            branch: a.worktree.then(|| a.branch(now)),
            automation: Some(a.name.clone()),
            ..Default::default()
        })?;
        Ok(Ok(agent.id))
    }
}
