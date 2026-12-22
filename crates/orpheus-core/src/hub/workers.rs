//! Coordinators and their workers. A coordinator starts workers and ends its
//! turn; a report, a question or a worker that stops wakes it up again.

use super::*;
use crate::settings::Workers;

const MAX_LIVE_WORKERS: usize = 4;
const MAX_LIVE_WORKERS_SAVING: usize = 2;
/// Over a coordinator's whole life.
const MAX_WORKERS: usize = 8;
/// How many coordinators can stand above a worker.
const MAX_DEPTH: usize = 2;
const MAX_DEPTH_SAVING: usize = 1;

/// The most of a worker's patch a coordinator is handed.
const MAX_PATCH_BYTES: usize = 40_000;
/// Terminal lines shown when a worker has said nothing yet.
const READ_FALLBACK_LINES: usize = 20;

const REMINDER: &str = "[Orpheus] You ended your turn without reporting. If your task is finished, \
or you can't finish it, run `orpheus worker done --outcome succeeded|failed --body \"...\"`. \
If you are waiting for something, say what and end your turn.";

/// What `orpheus worker` asks for. The answer is the text to print.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum WorkerRequest {
    Start {
        spec: String,
        /// `claude`, `codex`, `opencode`, `antigravity` or `bot:<name>`; the coordinator's kind when empty.
        #[serde(default)]
        agent: Option<String>,
        #[serde(default)]
        new_worktree: bool,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        effort: Option<String>,
    },
    Done {
        outcome: Outcome,
        body: String,
    },
    Ls,
    Read {
        id: String,
        /// Lines of the terminal to add to the last message; none by default.
        lines: usize,
    },
    Diff {
        id: String,
        /// The patch itself, not only the list of files.
        #[serde(default)]
        full: bool,
        /// Only the files under these paths.
        #[serde(default)]
        paths: Vec<String>,
    },
    Send {
        id: String,
        body: String,
    },
    Stop {
        id: String,
    },
}

impl Hub {
    pub fn worker(self: &Arc<Self>, caller: &str, request: WorkerRequest) -> Result<String> {
        match request {
            WorkerRequest::Start {
                spec,
                agent,
                new_worktree,
                name,
                model,
                effort,
            } => {
                let worker = self.start_worker(
                    caller,
                    CreateAgent {
                        prompt: spec,
                        worktree: new_worktree,
                        branch: name,
                        model,
                        effort,
                        ..Default::default()
                    },
                    agent.as_deref(),
                )?;
                let place = worker
                    .branch
                    .filter(|_| worker.worktree.is_some())
                    .map_or("in your folder".into(), |b| format!("on branch {b}"));
                Ok(format!(
                    "worker:{} started {place}.\nOnce your workers are started, end your turn: Orpheus wakes you when one reports.",
                    worker.id
                ))
            }
            WorkerRequest::Done { outcome, body } => {
                self.report(caller, outcome, body)?;
                Ok("Reported. End your turn.".into())
            }
            WorkerRequest::Ls => Ok(self.list_workers(caller)),
            WorkerRequest::Read { id, lines } => self.read_worker(caller, &id, lines),
            WorkerRequest::Diff { id, full, paths } => {
                let worker = self.own_worker(caller, &id)?;
                self.worker_diff(&worker, full, &paths)
            }
            WorkerRequest::Send { id, body } => {
                self.follow_up(caller, &id, body)?;
                Ok("Sent. End your turn: Orpheus wakes you when the worker answers.".into())
            }
            WorkerRequest::Stop { id } => {
                let worker = self.own_worker(caller, &id)?;
                self.hush(&worker.id);
                self.kill_agent(&worker.id);
                Ok(format!("worker:{} stopped.", worker.id))
            }
        }
    }

    /// The workers of an agent, the oldest first.
    pub(super) fn workers_of(&self, id: &str) -> Vec<Agent> {
        let mut workers: Vec<Agent> = self.agents();
        workers.retain(|a| a.parent.as_deref() == Some(id));
        workers.sort_by_key(|a| a.created_at);
        workers
    }

    fn own_worker(&self, caller: &str, id: &str) -> Result<Agent> {
        let id = id
            .trim_start_matches("worker:")
            .trim_start_matches("agent:");
        self.agent(id)
            .ok()
            .filter(|a| a.parent.as_deref() == Some(caller))
            .with_context(|| format!("you have no worker {id}"))
    }

    fn depth(&self, id: &str) -> usize {
        let mut depth = 0;
        let mut parent = self.agent(id).ok().and_then(|a| a.parent);
        while let Some(p) = parent {
            depth += 1;
            parent = self.agent(&p).ok().and_then(|a| a.parent);
        }
        depth
    }

    /// Checks every limit before anything is created.
    fn start_worker(
        self: &Arc<Self>,
        caller: &str,
        mut req: CreateAgent,
        agent: Option<&str>,
    ) -> Result<Agent> {
        let lead = self.agent(caller)?;
        if req.prompt.trim().is_empty() {
            bail!("write the spec of the worker");
        }
        let (max_depth, max_live) = if lead.saving {
            (MAX_DEPTH_SAVING, MAX_LIVE_WORKERS_SAVING)
        } else {
            (MAX_DEPTH, MAX_LIVE_WORKERS)
        };
        if self.depth(caller) >= max_depth {
            bail!("you can't start workers of your own; do the work yourself");
        }
        let mine = self.workers_of(caller);
        if mine.len() >= MAX_WORKERS {
            bail!("limit of {MAX_WORKERS} workers per coordinator reached");
        }
        let at_work = mine
            .iter()
            .filter(|w| w.report.is_none() && w.state != AgentState::Exited)
            .count();
        if at_work >= max_live {
            bail!(
                "{max_live} workers are still at work; end your turn and start more when they report"
            );
        }
        match agent.unwrap_or_default() {
            "" => req.kind = Some(lead.kind),
            "claude" => req.kind = Some(AgentKind::Claude),
            "codex" => req.kind = Some(AgentKind::Codex),
            "opencode" => req.kind = Some(AgentKind::OpenCode),
            "antigravity" => req.kind = Some(AgentKind::Antigravity),
            other => match other.strip_prefix("bot:") {
                Some(name) => req.bot = Some(name.to_string()),
                None => bail!("--agent takes claude, codex, opencode, antigravity or bot:<name>"),
            },
        }
        if req.kind == Some(AgentKind::Shell) {
            bail!("a terminal can't be a worker");
        }
        if req.worktree {
            let from = worktree::current_branch(Path::new(&lead.cwd))
                .context("your folder is not on a branch, so a worker can't branch from it")?;
            req.base_branch = Some(from);
        } else {
            req.cwd = Some(lead.cwd.clone());
        }
        req.project = lead.project.clone();
        req.saving = Some(lead.saving);
        req.parent = Some(lead.id.clone());
        // A full app makes room by closing a worker that already reported.
        if self.running() >= self.max_live_agents() {
            self.release_finished(&mine);
        }
        self.create_agent(req)
    }

    fn release_finished(self: &Arc<Self>, workers: &[Agent]) {
        let Some(done) = workers
            .iter()
            .find(|w| w.report.is_some() && is_free(w.state))
        else {
            return;
        };
        self.kill_agent(&done.id);
        self.wait_exit(&done.id);
    }

    fn report(self: &Arc<Self>, id: &str, outcome: Outcome, body: String) -> Result<()> {
        let worker = self.agent(id)?;
        let lead = worker.parent.clone().context("you are not a worker")?;
        if worker.report.is_some() {
            bail!("you already reported; end your turn");
        }
        if body.trim().is_empty() {
            bail!("sum up what you did");
        }
        self.update(id, |a| {
            a.report = Some(Report {
                outcome,
                summary: body.trim().to_string(),
                at: now_ms(),
            });
            a.waiting_on = None;
        });
        let branch = worker
            .branch
            .as_ref()
            .filter(|_| worker.worktree.is_some())
            .map_or(String::new(), |b| format!("\nBranch: {b}"));
        let text = format!("{}\n\nworker:{id}{branch}", body.trim());
        self.post(
            &worker,
            &lead,
            MessageKind::WorkerDone,
            outcome.as_str().into(),
            text,
        )
    }

    /// A message outside the back-and-forth between agents, so the thread limit
    /// doesn't apply to it.
    fn post(
        self: &Arc<Self>,
        from: &Agent,
        to: &str,
        kind: MessageKind,
        subject: String,
        body: String,
    ) -> Result<()> {
        let Ok(target) = self.agent(to) else {
            return Ok(());
        };
        let mut message = Message {
            id: 0,
            thread: new_thread(),
            from_agent: from.id.clone(),
            from_name: display_name(from),
            to_agent: target.id.clone(),
            to_name: display_name(&target),
            kind,
            subject,
            body,
            created_at: now_ms(),
        };
        self.record(&mut message)?;
        if target.state != AgentState::Exited {
            self.inner
                .lock()
                .unwrap()
                .queues
                .entry(target.id.clone())
                .or_default()
                .push_back(message);
            self.deliver_next(&target.id);
        }
        Ok(())
    }

    /// More work, a correction or an answer for a worker, which reports again.
    fn follow_up(self: &Arc<Self>, caller: &str, id: &str, body: String) -> Result<()> {
        let worker = self.own_worker(caller, id)?;
        if body.trim().is_empty() {
            bail!("the message is empty");
        }
        if worker.state == AgentState::Exited {
            self.resume_agent(&worker.id)?;
        }
        self.update(&worker.id, |a| {
            a.report = None;
            a.silent_stops = 0;
        });
        let kind = if worker.waiting_on.is_some() {
            MessageKind::Reply
        } else {
            MessageKind::Note
        };
        self.post(&self.agent(caller)?, &worker.id, kind, String::new(), body)
    }

    fn list_workers(&self, caller: &str) -> String {
        let workers = self.workers_of(caller);
        if workers.is_empty() {
            return "You have no workers.".into();
        }
        let lines: Vec<String> = workers
            .iter()
            .map(|w| {
                let state = format!("{:?}", w.state).to_lowercase();
                let outcome = w.report.as_ref().map_or("-", |r| r.outcome.as_str());
                format!(
                    "worker:{}  {state:<9} {outcome:<9} +{} -{}  {}",
                    w.id, w.added, w.removed, w.title
                )
            })
            .collect();
        lines.join("\n")
    }

    /// What a worker changed. The coordinator pays for every token it reads, so by
    /// default it gets the files and their line counts, and asks for a patch.
    fn worker_diff(&self, worker: &Agent, full: bool, paths: &[String]) -> Result<String> {
        let Some(base) = &worker.base else {
            return Ok("No changes.".into());
        };
        if !full && paths.is_empty() {
            let files = git_diff::stats(Path::new(&worker.cwd), base)?;
            if files.is_empty() {
                return Ok("No changes.".into());
            }
            let mut lines: Vec<String> = files
                .iter()
                .map(|f| format!("+{} -{}  {}", f.added, f.removed, f.path))
                .collect();
            lines.push(format!(
                "\nThe patch is not shown. `orpheus worker diff {} --full`, or `--path <file>` for some files.",
                worker.id
            ));
            return Ok(lines.join("\n"));
        }
        let patch = self.diff_patch(&worker.id)?;
        let patch = if paths.is_empty() {
            patch
        } else {
            only_paths(&patch, paths)
        };
        Ok(cut(patch, MAX_PATCH_BYTES))
    }

    /// The last thing the worker said. The terminal is a screen of an interface, not
    /// text, so it is only added when asked for or when there is nothing else.
    fn read_worker(&self, caller: &str, id: &str, lines: usize) -> Result<String> {
        let worker = self.own_worker(caller, id)?;
        let lines = if lines == 0 && worker.last_message.trim().is_empty() {
            READ_FALLBACK_LINES
        } else {
            lines
        };
        let mut text = format!("Last message: {}", worker.last_message);
        if lines > 0 {
            let screen = self
                .pty(&worker.id)
                .map(|pty| pty.tail(lines))
                .unwrap_or_default();
            text.push_str(&format!("\n\n--- terminal ---\n{screen}"));
        }
        Ok(text)
    }

    /// Keeps a worker that is about to be stopped from raising an escalation.
    pub(super) fn hush(self: &Arc<Self>, id: &str) {
        self.update(id, |a| {
            if a.state != AgentState::Exited {
                a.silent_stops = 2;
            }
        });
    }

    /// Tells the coordinator that a worker stopped without reporting.
    pub(super) fn escalate(self: &Arc<Self>, id: &str, why: &str) {
        let Ok(worker) = self.agent(id) else {
            return;
        };
        let Some(lead) = worker.parent.clone() else {
            return;
        };
        if worker.report.is_some() || worker.silent_stops >= 2 {
            return;
        }
        self.update(id, |a| a.silent_stops = 2);
        let body = format!(
            "worker:{id} {why} without reporting.\nLast message: {}",
            worker.last_message
        );
        if let Err(e) = self.post(&worker, &lead, MessageKind::Escalation, String::new(), body) {
            eprintln!("orpheus: escalating {id}: {e:#}");
        }
    }

    /// Tells the coordinator about workers that are alive but not moving. Once
    /// for each state they get stuck in.
    pub fn check_stuck_workers(self: &Arc<Self>, now: u64) {
        let limits = self.settings().workers;
        let stuck: Vec<(Agent, &str)> = {
            let inner = self.inner.lock().unwrap();
            inner
                .agents
                .values()
                .filter(|a| a.parent.is_some() && a.report.is_none() && !a.stuck_warned)
                .filter_map(|a| {
                    let output = inner.live.get(&a.id)?.last_output;
                    let why = stuck(a.state, a.state_since, output, now, &limits)?;
                    Some((a.clone(), why))
                })
                .collect()
        };
        for (worker, why) in stuck {
            let Some(lead) = worker.parent.clone() else {
                continue;
            };
            self.update(&worker.id, |a| a.stuck_warned = true);
            let body = format!(
                "worker:{0} {why}. It is still running: `orpheus worker read {0}` shows its \
                 screen.\nLast message: {1}",
                worker.id, worker.last_message
            );
            if let Err(e) = self.post(&worker, &lead, MessageKind::Escalation, String::new(), body)
            {
                eprintln!("orpheus: escalating {}: {e:#}", worker.id);
            }
        }
    }

    /// A worker that ends a turn without reporting is reminded once; the next
    /// time, its coordinator hears about it.
    pub(super) fn after_turn(self: &Arc<Self>, id: &str) {
        let Ok(worker) = self.agent(id) else {
            return;
        };
        let waiting_for_workers = self
            .workers_of(id)
            .iter()
            .any(|w| w.report.is_none() && w.state != AgentState::Exited);
        if worker.parent.is_none()
            || worker.report.is_some()
            || worker.waiting_on.is_some()
            || !is_free(worker.state)
            || waiting_for_workers
        {
            return;
        }
        if worker.silent_stops > 0 {
            return self.escalate(id, "ended its turn twice");
        }
        let Ok(pty) = self.pty(id) else {
            return;
        };
        self.update(id, |a| {
            a.silent_stops = 1;
            a.state = AgentState::Working;
        });
        paste(pty, REMINDER.into(), true);
    }
}

/// Why a worker counts as stuck, if it does.
fn stuck(
    state: AgentState,
    since: u64,
    last_output: u64,
    now: u64,
    limits: &Workers,
) -> Option<&'static str> {
    let past = |from: u64, minutes: u32| now.saturating_sub(from) > u64::from(minutes) * 60_000;
    match state {
        AgentState::NeedsYou if past(since, limits.waiting_minutes) => {
            Some("has been waiting for the user's answer")
        }
        AgentState::Working if past(since.max(last_output), limits.quiet_minutes) => {
            Some("has gone quiet in the middle of its turn")
        }
        _ => None,
    }
}

/// The files of a `git diff` that are under one of `paths`.
fn only_paths(patch: &str, paths: &[String]) -> String {
    let wanted = |file: &str| {
        paths
            .iter()
            .any(|p| file == p || file.starts_with(&format!("{}/", p.trim_end_matches('/'))))
    };
    let mut kept = String::new();
    let mut keep = false;
    for line in patch.split_inclusive('\n') {
        if let Some(rest) = line.strip_prefix("diff --git a/") {
            let file = rest.split(" b/").next().unwrap_or_default();
            keep = wanted(file);
        }
        if keep {
            kept.push_str(line);
        }
    }
    if kept.is_empty() {
        "No changes in those paths.".into()
    } else {
        kept
    }
}

/// `text` cut to `limit` bytes, with a note when something was left out.
fn cut(mut text: String, limit: usize) -> String {
    if text.len() > limit {
        let mut end = limit;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("\n… cut here. Ask for fewer files with `--path`.\n");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worker_is_stuck_after_waiting_or_saying_nothing_for_long() {
        let limits = Workers {
            waiting_minutes: 10,
            quiet_minutes: 30,
            ..Workers::default()
        };
        let at = |state, output, minutes: u64| {
            stuck(state, 0, output, minutes * 60_000, &limits).is_some()
        };
        assert!(!at(AgentState::NeedsYou, 0, 9) && at(AgentState::NeedsYou, 0, 11));
        assert!(!at(AgentState::Working, 0, 29) && at(AgentState::Working, 0, 31));
        // Output starts the count again.
        assert!(!at(AgentState::Working, 20 * 60_000, 31));
        assert!(!at(AgentState::Idle, 0, 600));
    }

    #[test]
    fn a_patch_can_be_narrowed_to_some_paths() {
        let patch =
            "diff --git a/src/a.rs b/src/a.rs\n+one\ndiff --git a/docs/b.md b/docs/b.md\n+two\n";
        assert_eq!(
            only_paths(patch, &["src".into()]),
            "diff --git a/src/a.rs b/src/a.rs\n+one\n"
        );
        assert_eq!(
            only_paths(patch, &["docs/b.md".into()]),
            "diff --git a/docs/b.md b/docs/b.md\n+two\n"
        );
        assert_eq!(
            only_paths(patch, &["srcs".into()]),
            "No changes in those paths."
        );
    }

    #[test]
    fn a_long_patch_is_cut_with_a_note() {
        let long = "é".repeat(30);
        let out = cut(long, 11);
        assert!(out.starts_with("ééééé"), "{out}");
        assert!(out.contains("cut here"));
        assert_eq!(cut("short".into(), 100), "short");
    }
}
