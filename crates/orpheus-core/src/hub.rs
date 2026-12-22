//! Owns the state: live agents, terminals, delivery queues and projects.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

use crate::agent::{Agent, AgentKind, AgentState, IssueRef, Outcome, Report, Setup};
use crate::ai_info::{self, AgentInfo, Homes};
use crate::bots::{self, Bot, BotSpec};
use crate::chat::{self, Chat, Cursor};
use crate::github::{self, Issue, Logged, Outcome as CheckOutcome, PrStatus};
use crate::launch::{self, Launch, Programs, Worker};
use crate::merge::{self, MergePlan, Method, PrDraft};
use crate::messages::{Message, MessageKind, SendRequest, sanitize};
use crate::models::{self, Catalog};
use crate::project_config::{self, Commands, ProjectConfig};
use crate::pty::{Pty, Sink, Spawn};
use crate::question::{self, Answer, Question, QuestionKind};
use crate::settings::Settings;
use crate::spend::{self, Spend, Sum};
use crate::status::{self, HookEvent};
use crate::store::Store;
use crate::usage::{self, Limits, Usage};
use crate::{git_diff, naming, now_ms, worktree};

/// Guards against bots that keep replying to each other forever.
mod auto_fix;
mod automations;
mod terminals;
mod workers;

pub use automations::Scheduled;
use terminals::OpenTerminal;
pub use terminals::ProjectTerminal;
pub use workers::WorkerRequest;

const MAX_THREAD_MESSAGES: usize = 30;
const MAX_LIVE_AGENTS: usize = 24;
const MAX_RUNNERS: usize = 4;
const MAX_RUNNERS_SAVING: usize = 2;
const KILL_WAIT: Duration = Duration::from_secs(3);
const STARTUP_GRACE: Duration = Duration::from_secs(12);
const ARCHIVE_WAIT: Duration = Duration::from_secs(60);
const SHELL_QUIET_MS: u64 = 3_000;
/// Slightly less than the hook timeout, so the answer arrives before it.
const ASK_WAIT: Duration = Duration::from_secs(launch::PERMISSION_TIMEOUT_SECS - 20);

pub struct Config {
    /// Database, generated settings and the CLI script.
    pub data_dir: PathBuf,
    pub bots_dir: PathBuf,
    pub worktrees_dir: PathBuf,
    /// Executable and arguments that implement the `orpheus` CLI.
    pub cli_command: Vec<String>,
    pub programs: Programs,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HubEvent {
    Agent { agent: Box<Agent> },
    Removed { id: String },
    Message { message: Box<Message> },
    Settings { settings: Box<Settings> },
    Usage { usage: Vec<Usage> },
    TerminalOpened { terminal: ProjectTerminal },
    TerminalClosed { id: String },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CreateAgent {
    pub project: String,
    #[serde(default)]
    pub kind: Option<AgentKind>,
    #[serde(default)]
    pub bot: Option<String>,
    #[serde(default)]
    pub prompt: String,
    /// Over the bot's and the settings' choice.
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
    /// Token saving mode for this task; the settings decide when absent.
    #[serde(default)]
    pub saving: Option<bool>,
    #[serde(default)]
    pub worktree: bool,
    #[serde(default)]
    pub branch: Option<String>,
    /// Branch the worktree starts from and merges back into; the current one
    /// by default.
    #[serde(default)]
    pub base_branch: Option<String>,
    /// Working directory when there is no new worktree (default: the project).
    #[serde(default)]
    pub cwd: Option<String>,
    /// Set by `create_race` only.
    #[serde(skip)]
    pub race: Option<String>,
    /// Splits the task between workers.
    #[serde(default)]
    pub coordinator: bool,
    /// Set for workers only.
    #[serde(skip)]
    pub parent: Option<String>,
    /// The issue the prompt was taken from.
    #[serde(default)]
    pub issue: Option<IssueRef>,
    /// Set by automations only.
    #[serde(skip)]
    pub automation: Option<String>,
    /// The settings decide when absent.
    #[serde(default)]
    pub auto_fix: Option<bool>,
}

/// What `.orpheus.toml` asks to run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSetup {
    #[serde(flatten)]
    pub commands: Commands,
    pub trusted: bool,
}

/// The same task given to several agents, each on its own worktree.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RaceRequest {
    pub project: String,
    pub prompt: String,
    #[serde(default)]
    pub base_branch: Option<String>,
    #[serde(default)]
    pub saving: Option<bool>,
    pub runners: Vec<Runner>,
    #[serde(default)]
    pub issue: Option<IssueRef>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Runner {
    #[serde(default)]
    pub kind: Option<AgentKind>,
    #[serde(default)]
    pub bot: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub effort: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SpendReport {
    pub total: Sum,
    pub projects: Vec<SpendRow>,
    pub bots: Vec<SpendRow>,
    pub tasks: Vec<TaskSpend>,
    /// What was spent each UTC day, oldest first. Days with no spend are left out.
    pub days: Vec<SpendRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpendRow {
    pub name: String,
    #[serde(flatten)]
    pub sum: Sum,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskSpend {
    pub id: String,
    pub title: String,
    pub who: String,
    pub project: String,
    pub archived: bool,
    pub saving: bool,
    #[serde(flatten)]
    pub sum: Sum,
    /// The task and its workers together, on a coordinator that has any.
    pub team: Option<Sum>,
}

/// Most expensive first.
fn ranked(sums: BTreeMap<String, Sum>) -> Vec<SpendRow> {
    let mut rows: Vec<SpendRow> = sums
        .into_iter()
        .map(|(name, sum)| SpendRow { name, sum })
        .collect();
    rows.sort_by(|a, b| b.sum.usd.total_cmp(&a.sum.usd));
    rows
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Branches {
    pub all: Vec<String>,
    pub current: Option<String>,
    /// The repository's main branch, where new tasks start.
    pub default: Option<String>,
    /// Merged or stale branches, listed apart.
    pub older: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Archived {
    #[serde(flatten)]
    pub agent: Agent,
    pub worktree_exists: bool,
}

type Listener = Box<dyn Fn(HubEvent) + Send + Sync>;

struct Live {
    pty: Arc<Pty>,
    token: String,
    last_output: u64,
    hooked: bool,
}

#[derive(Default)]
struct Inner {
    agents: BTreeMap<String, Agent>,
    live: HashMap<String, Live>,
    queues: HashMap<String, VecDeque<Message>>,
    pending: HashMap<String, Vec<Pending>>,
}

/// A hook on hold, waiting for the user's decision.
struct Pending {
    question: Question,
    tool: String,
    input: serde_json::Value,
    reply: mpsc::Sender<serde_json::Value>,
}

pub struct Hub {
    config: Config,
    /// What the agents' hooks run.
    cli: PathBuf,
    /// The same for scripts run by sh, which is what `ORPHEUS_CLI` holds.
    cli_sh: PathBuf,
    inner: Mutex<Inner>,
    /// Shells opened on a project, apart from the agents.
    terminals: Mutex<BTreeMap<String, OpenTerminal>>,
    store: Mutex<Store>,
    settings: Mutex<Settings>,
    /// Plan limits, as the providers last reported them.
    limits: Mutex<Limits>,
    /// The models each CLI listed, so it is asked once.
    models: Mutex<HashMap<AgentKind, Catalog>>,
    listener: OnceLock<Listener>,
    server_url: OnceLock<String>,
    /// One automation starts at a time.
    automating: Mutex<()>,
    /// One round of auto-fix at a time.
    fixing: Mutex<()>,
    /// One transcript is read at a time.
    scanning: Mutex<()>,
    /// What each subagent has done, by the length of its transcript when read.
    activity: Mutex<HashMap<PathBuf, (u64, u32, u64)>>,
    /// Set on shutdown: agents that exit then are not reported.
    closing: AtomicBool,
}

impl Hub {
    /// Opens the database, starts the hooks server and the periodic maintenance.
    pub fn start(config: Config) -> Result<Arc<Hub>> {
        std::fs::create_dir_all(config.data_dir.join("bin"))?;
        std::fs::create_dir_all(&config.bots_dir)?;
        let (cli, cli_sh) = write_cli_script(&config.data_dir.join("bin"), &config.cli_command)?;
        let store = Store::open(&config.data_dir.join("orpheus.db"))?;

        let mut inner = Inner::default();
        for mut agent in store.agents()? {
            // The processes died along with the previous app.
            if agent.state != AgentState::Exited {
                agent.state = AgentState::Exited;
                agent.subagents = 0;
                agent.waiting_on = None;
                agent.question = None;
                agent.setup = None;
                store.save_agent(&agent)?;
            }
            inner.agents.insert(agent.id.clone(), agent);
        }

        let settings = Settings::load(&config.data_dir);
        let hub = Arc::new(Hub {
            settings: Mutex::new(settings),
            limits: Mutex::new(Limits::load(&config.data_dir)),
            models: Mutex::default(),
            config,
            cli,
            cli_sh,
            inner: Mutex::new(inner),
            terminals: Mutex::default(),
            store: Mutex::new(store),
            listener: OnceLock::new(),
            server_url: OnceLock::new(),
            automating: Mutex::default(),
            fixing: Mutex::default(),
            scanning: Mutex::default(),
            activity: Mutex::default(),
            closing: AtomicBool::new(false),
        });
        let url = crate::hooks_server::serve(&hub)?;
        hub.server_url.set(url).expect("server started once");

        let weak_usage = Arc::downgrade(&hub);
        std::thread::spawn(move || {
            loop {
                if let Some(hub) = weak_usage.upgrade() {
                    let agents = hub.agents();
                    if agents.iter().any(|a| a.kind == AgentKind::Antigravity) {
                        hub.refresh_antigravity_usage();
                    }
                    if agents.iter().any(|a| a.kind == AgentKind::OpenCode) {
                        hub.refresh_opencode_usage();
                    }
                } else {
                    break;
                }
                std::thread::sleep(Duration::from_secs(60));
            }
        });

        let weak = Arc::downgrade(&hub);
        std::thread::spawn(move || {
            let mut tick = 0u32;
            loop {
                std::thread::sleep(Duration::from_secs(1));
                let Some(hub) = weak.upgrade() else { break };
                tick = tick.wrapping_add(1);
                hub.quiet_shells();
                if tick.is_multiple_of(5) {
                    hub.refresh_diffs();
                }
                if tick.is_multiple_of(hub.settings().auto_fix.seconds()) {
                    let hub = hub.clone();
                    std::thread::spawn(move || hub.run_auto_fix());
                }
                if tick.is_multiple_of(30) {
                    hub.check_stuck_workers(now_ms());
                    // A precheck or a new worktree must not hold up the other chores.
                    std::thread::spawn(move || hub.run_due_automations(now_ms()));
                }
            }
        });
        Ok(hub)
    }

    pub fn subscribe(&self, f: impl Fn(HubEvent) + Send + Sync + 'static) {
        let _ = self.listener.set(Box::new(f));
    }

    fn emit(&self, event: HubEvent) {
        if let Some(f) = self.listener.get() {
            f(event);
        }
    }

    // ----- projects, bots and queries -----

    pub fn add_project(&self, path: &str) -> Result<String> {
        let root = worktree::repo_root(Path::new(path))
            .map(|p| p.to_string_lossy().into_owned())
            .or_else(|_| {
                let p = crate::platform::canonical(Path::new(path))?;
                anyhow::ensure!(p.is_dir(), "{path} is not a folder");
                Ok::<_, anyhow::Error>(p.to_string_lossy().into_owned())
            })?;
        self.store.lock().unwrap().add_project(&root)?;
        Ok(root)
    }

    /// Takes a project off the list of projects. The folder, its worktrees and
    /// the tasks already made in it stay as they are; a task made in it later
    /// puts it back. Its terminals are closed: the list is the way to them.
    pub fn remove_project(&self, path: &str) -> Result<()> {
        self.store.lock().unwrap().remove_project(path)?;
        for terminal in self.terminals() {
            if terminal.project == path {
                self.close_terminal(&terminal.id);
            }
        }
        Ok(())
    }

    /// Which programs Orpheus needs are installed here, and whether `gh` is signed in.
    pub fn check_tools(&self) -> Vec<crate::tools::Tool> {
        crate::tools::check(&self.config.programs)
    }

    pub fn projects(&self) -> Result<Vec<String>> {
        self.store.lock().unwrap().projects()
    }

    pub fn agents(&self) -> Vec<Agent> {
        self.inner
            .lock()
            .unwrap()
            .agents
            .values()
            .cloned()
            .collect()
    }

    pub fn agent(&self, id: &str) -> Result<Agent> {
        self.inner
            .lock()
            .unwrap()
            .agents
            .get(id)
            .cloned()
            .with_context(|| format!("agent {id} does not exist"))
    }

    /// Agents whose process is still alive.
    pub fn running(&self) -> usize {
        let inner = self.inner.lock().unwrap();
        inner
            .agents
            .values()
            .filter(|a| a.state != AgentState::Exited)
            .count()
    }

    /// Local branches of a project and the one checked out. Empty outside git.
    pub fn branches(&self, project: &str) -> Branches {
        let dir = Path::new(project);
        let current = worktree::current_branch(dir);
        let default = worktree::default_branch(dir).or_else(|| current.clone());
        let older = worktree::older_branches(dir, default.as_deref(), now_ms() / 1000)
            .into_iter()
            .filter(|b| current.as_ref() != Some(b))
            .collect();
        Branches {
            all: worktree::branches(dir).unwrap_or_default(),
            current,
            default,
            older,
        }
    }

    /// The models of an agent's CLI. `refresh` asks it again.
    pub fn models(&self, kind: AgentKind, refresh: bool) -> Catalog {
        if !refresh && let Some(known) = self.models.lock().unwrap().get(&kind) {
            return known.clone();
        }
        let listed = models::list(kind, &self.config.programs, &self.config.data_dir);
        // A failure is asked about again next time.
        if listed.source == models::Source::Cli {
            self.models.lock().unwrap().insert(kind, listed.clone());
        }
        listed
    }

    pub fn bots(&self) -> Vec<Bot> {
        bots::list(&self.config.bots_dir)
    }

    pub fn messages(&self) -> Result<Vec<Message>> {
        self.store.lock().unwrap().messages()
    }

    pub fn diff_stats(&self, id: &str) -> Result<Vec<git_diff::FileStat>> {
        let a = self.agent(id)?;
        match &a.base {
            Some(base) => git_diff::stats(Path::new(&a.cwd), base),
            None => Ok(Vec::new()),
        }
    }

    pub fn diff_patch(&self, id: &str) -> Result<String> {
        let a = self.agent(id)?;
        match &a.base {
            Some(base) => git_diff::patch(Path::new(&a.cwd), base),
            None => Ok(String::new()),
        }
    }

    pub fn ai_info(&self, id: &str) -> Result<AgentInfo> {
        let a = self.agent(id)?;
        let orpheus = match a.kind {
            AgentKind::Codex => launch::codex_hook_settings(&self.cli),
            AgentKind::OpenCode => launch::opencode_hook_settings(&self.cli),
            AgentKind::Antigravity => launch::antigravity_hook_settings(&self.cli),
            _ => launch::claude_settings(
                &self.cli,
                a.bot.is_some() || a.coordinator || a.parent.is_some(),
            ),
        };
        let homes = Homes::from_env();
        Ok(ai_info::collect(
            &a,
            &self.config.bots_dir,
            &homes,
            &orpheus,
        ))
    }

    /// The conversation of a Claude agent, or of one of its subagents, after
    /// what the client already has. An exited agent keeps it: it is read from
    /// the transcript.
    pub fn chat(&self, id: &str, after: Option<Cursor>, subagent: Option<&str>) -> Result<Chat> {
        let a = self.agent(id)?;
        let nothing = Chat {
            reset: after.is_some(),
            ..Chat::default()
        };
        if a.kind == AgentKind::OpenCode {
            let Some(session) = a.session_id.clone().filter(|s| !s.is_empty()) else {
                return Ok(nothing);
            };
            let file = format!("opencode:{session}");
            let (offset, reset) = match &after {
                Some(c) if c.file == file => (c.offset, false),
                Some(_) => (0, true),
                None => (0, false),
            };
            let (entries, offset) = chat::read_opencode(&session, offset).unwrap_or_default();
            return Ok(Chat {
                cursor: Some(Cursor { file, offset }),
                reset,
                entries,
                subagents: Vec::new(),
            });
        }
        if a.kind == AgentKind::Antigravity {
            let path = a.transcript_path.as_deref().map(PathBuf::from).or_else(|| {
                a.session_id.as_ref().map(|sid| {
                    crate::platform::home_dir()
                        .unwrap_or_default()
                        .join(".gemini/antigravity-cli/brain")
                        .join(sid)
                        .join(".system_generated/logs/transcript.jsonl")
                })
            });
            let Some(path) = path else {
                return Ok(nothing);
            };
            let length = match std::fs::metadata(&path) {
                Ok(meta) => meta.len(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(nothing),
                Err(e) => return Err(e).context("opening the transcript"),
            };
            let file = path.to_string_lossy().into_owned();
            let (offset, reset) = match after {
                Some(c) if c.file == file && c.offset <= length => (c.offset, false),
                Some(_) => (0, true),
                None => (0, false),
            };
            let (entries, offset) = chat::read_antigravity(&path, offset)?;
            return Ok(Chat {
                cursor: Some(Cursor { file, offset }),
                reset,
                entries,
                subagents: Vec::new(),
            });
        }
        if a.kind != AgentKind::Claude {
            bail!("this agent has no chat view");
        }
        let Some(main) = a.transcript_path.map(PathBuf::from) else {
            return Ok(nothing);
        };
        let path = match subagent {
            Some(agent) => chat::subagent_transcript(&main, agent)?,
            None => main.clone(),
        };
        // A new session has not written its file yet.
        let length = match std::fs::metadata(&path) {
            Ok(meta) => meta.len(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(nothing),
            Err(e) => return Err(e).context("opening the transcript"),
        };
        let file = path.to_string_lossy().into_owned();
        // Another session, or a file rewritten shorter, is read from the start.
        let (offset, reset) = match after {
            Some(c) if c.file == file && c.offset <= length => (c.offset, false),
            Some(_) => (0, true),
            None => (0, false),
        };
        let (entries, offset) = chat::read(&path, offset)?;
        let mut subagents = chat::subagents(&main);
        let mut activity = self.activity.lock().unwrap();
        for sub in &mut subagents {
            let Ok(path) = chat::subagent_transcript(&main, &sub.agent) else {
                continue;
            };
            let length = std::fs::metadata(&path).map_or(0, |m| m.len());
            let known = activity.get(&path).filter(|(read, ..)| *read == length);
            (sub.tools, sub.seconds) = match known {
                Some(&(_, tools, seconds)) => (tools, seconds),
                None => {
                    let (tools, seconds) = chat::activity(&path);
                    activity.insert(path, (length, tools, seconds));
                    (tools, seconds)
                }
            };
        }
        Ok(Chat {
            cursor: Some(Cursor { file, offset }),
            reset,
            entries,
            subagents,
        })
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    pub fn save_settings(self: &Arc<Self>, settings: Settings) -> Result<Settings> {
        let saved = settings.save(&self.config.data_dir)?;
        *self.settings.lock().unwrap() = saved.clone();
        // The new prices apply to what was already spent too.
        for agent in self.agents() {
            let total = spend::sum(&agent.spend, None, &saved.prices);
            self.update(&agent.id, |a| a.total = total);
        }
        self.emit(HubEvent::Settings {
            settings: Box::new(saved.clone()),
        });
        Ok(saved)
    }

    // ----- limits -----

    fn max_live_agents(&self) -> usize {
        let saving = self.settings().saving;
        if saving.enabled {
            saving.max_live_agents.min(MAX_LIVE_AGENTS)
        } else {
            MAX_LIVE_AGENTS
        }
    }

    fn max_thread_messages(&self, saver: bool) -> usize {
        let saving = self.settings().saving;
        if saver || saving.enabled {
            saving.max_thread_messages.min(MAX_THREAD_MESSAGES)
        } else {
            MAX_THREAD_MESSAGES
        }
    }

    // ----- lifecycle -----

    pub fn create_agent(self: &Arc<Self>, req: CreateAgent) -> Result<Agent> {
        let limit = self.max_live_agents();
        if self.running() >= limit {
            bail!("limit of {limit} running agents reached");
        }
        let project = self.add_project(&req.project)?;
        let bot = match &req.bot {
            Some(name) => Some(bots::load(&self.config.bots_dir, name)?),
            None => None,
        };
        let settings = self.settings();
        let kind = bot
            .as_ref()
            .map(|b| b.agent)
            .or(req.kind)
            .unwrap_or(settings.default_agent);
        let defaults = if req.parent.is_some() {
            settings.worker_defaults_for(kind)
        } else {
            settings.defaults_for(kind)
        };
        let saving = kind != AgentKind::Shell && req.saving.unwrap_or(settings.saving.enabled);
        let cheap = if saving {
            settings.saving.choice_for(kind)
        } else {
            Default::default()
        };
        let worktrees = settings
            .worktrees_dir
            .as_ref()
            .map_or_else(|| self.config.worktrees_dir.clone(), PathBuf::from);

        let id = uuid::Uuid::new_v4().to_string();
        let mut title = status::first_line(&req.prompt, 80);
        let mut cwd = req.cwd.clone().unwrap_or_else(|| project.clone());
        if title.is_empty() && kind == AgentKind::Shell {
            title = "terminal".into();
        }
        let mut tree = None;
        let mut branch = None;
        let mut base_branch = None;
        let mut setup = None;
        if req.worktree {
            let config = self.approved_config(&project)?;
            let start = match chosen(req.base_branch) {
                Some(b) => {
                    if !worktree::branches(Path::new(&project))?.contains(&b) {
                        bail!("there is no local branch named {b}");
                    }
                    let start = format!("refs/heads/{b}");
                    base_branch = Some(b);
                    start
                }
                None => {
                    base_branch = worktree::current_branch(Path::new(&project));
                    "HEAD".into()
                }
            };
            let wanted = match (&req.branch, &req.issue) {
                (Some(b), _) if !b.is_empty() => b.clone(),
                (_, Some(issue)) => issue_branch(issue.number, &title),
                _ => naming::branch(&self.config.programs, kind, &req.prompt, &title),
            };
            let (dir, name) = worktree::create(Path::new(&project), &worktrees, &wanted, &start)?;
            if let Err(e) = project_config::prepare(Path::new(&project), &dir, &config) {
                if let Err(e) = worktree::remove(Path::new(&project), &dir, true) {
                    eprintln!("orpheus: removing {}: {e:#}", dir.display());
                }
                return Err(e);
            }
            setup = config.setup;
            cwd = dir.to_string_lossy().into_owned();
            tree = Some(cwd.clone());
            branch = Some(name);
        }
        let dir = PathBuf::from(&cwd);
        let has_prompt = !req.prompt.is_empty() && kind != AgentKind::Shell;
        let mut agent = Agent {
            id: id.clone(),
            kind,
            bot: bot.as_ref().map(|b| b.name.clone()),
            project,
            branch: branch.or_else(|| worktree::current_branch(&dir)),
            worktree: tree,
            base: worktree::head(&dir),
            cwd,
            state: match kind {
                AgentKind::Claude => AgentState::Starting,
                AgentKind::Codex | AgentKind::OpenCode | AgentKind::Antigravity if has_prompt => {
                    AgentState::Working
                }
                _ => AgentState::Idle,
            },
            title,
            last_message: String::new(),
            state_since: now_ms(),
            session_id: None,
            subagents: 0,
            added: 0,
            removed: 0,
            waiting_on: None,
            exit_code: None,
            created_at: now_ms(),
            base_branch,
            question: None,
            model: chosen(req.model)
                .or(cheap.model)
                .or_else(|| bot.as_ref().and_then(|b| b.model.clone()))
                .or(defaults.model),
            effort: chosen(req.effort)
                .or(cheap.effort)
                .or_else(|| bot.as_ref().and_then(|b| b.effort.clone()))
                .or(defaults.effort),
            transcript_path: None,
            spend: Spend::default(),
            total: Sum::default(),
            saving,
            race: req.race,
            parent: req.parent,
            coordinator: req.coordinator && kind != AgentKind::Shell,
            report: None,
            silent_stops: 0,
            context_percent: None,
            setup: None,
            pr_sent: Vec::new(),
            issue: req.issue,
            automation: req.automation,
            auto_fix: kind != AgentKind::Shell
                && req.worktree
                && req.auto_fix.unwrap_or(settings.auto_fix.enabled),
            auto_rounds: 0,
            auto_pr: None,
            stuck_warned: false,
        };
        if setup.is_some() {
            agent.setup = Some(Setup::Running);
            agent.state = AgentState::Starting;
            agent.last_message = "Running the setup".into();
        }

        let system = bot.as_ref().map(Bot::system_prompt);
        self.spawn_process(
            &agent,
            &req.prompt,
            system.as_deref(),
            None,
            setup.as_deref(),
        )?;
        Ok(agent)
    }

    // ----- races -----

    pub fn create_race(self: &Arc<Self>, req: RaceRequest) -> Result<Vec<Agent>> {
        let saving = req.saving.unwrap_or(self.settings().saving.enabled);
        let max = if saving {
            MAX_RUNNERS_SAVING
        } else {
            MAX_RUNNERS
        };
        let count = req.runners.len();
        if !(2..=max).contains(&count) {
            bail!("a race takes from 2 to {max} agents");
        }
        if req.prompt.trim().is_empty() {
            bail!("describe the task");
        }
        // Checked up front, so a race doesn't start only in part.
        let limit = self.max_live_agents();
        if self.running() + count > limit {
            bail!("limit of {limit} running agents reached");
        }
        for runner in &req.runners {
            if runner.kind == Some(AgentKind::Shell) {
                bail!("a terminal can't race");
            }
            if let Some(name) = &runner.bot {
                bots::load(&self.config.bots_dir, name)?;
            }
        }
        let project = self.add_project(&req.project)?;
        if worktree::head(Path::new(&project)).is_none() {
            bail!("a race needs a git repository with a commit");
        }
        // One name for the whole race, asked of the first runner's CLI.
        let first = &req.runners[0];
        let kind = match &first.bot {
            Some(name) => bots::load(&self.config.bots_dir, name)?.agent,
            None => first.kind.unwrap_or(self.settings().default_agent),
        };
        let name = naming::branch(
            &self.config.programs,
            kind,
            &req.prompt,
            &status::first_line(&req.prompt, 80),
        );
        // `race/` already says what kind of branch it is.
        let slug = name.rsplit('/').next().unwrap_or(&name).to_string();
        let race = uuid::Uuid::new_v4().to_string();
        let mut started = Vec::new();
        for (i, runner) in req.runners.into_iter().enumerate() {
            let created = self.create_agent(CreateAgent {
                project: project.clone(),
                kind: runner.kind,
                bot: runner.bot,
                model: runner.model,
                effort: runner.effort,
                prompt: req.prompt.clone(),
                saving: Some(saving),
                worktree: true,
                branch: Some(format!("race/{slug}-{}", i + 1)),
                base_branch: req.base_branch.clone(),
                race: Some(race.clone()),
                issue: req.issue.clone(),
                ..Default::default()
            });
            match created {
                Ok(agent) => started.push(agent),
                Err(e) => {
                    for agent in &started {
                        if let Err(e) = self.discard(&agent.id) {
                            eprintln!("orpheus: undoing a race: {e:#}");
                        }
                    }
                    return Err(e);
                }
            }
        }
        Ok(started)
    }

    /// Keeps one runner of a race and discards the others, worktrees included.
    /// Their branches stay.
    pub fn pick_race(self: &Arc<Self>, winner: &str) -> Result<()> {
        let race = self
            .agent(winner)?
            .race
            .context("this task is not part of a race")?;
        let others = self
            .agents()
            .into_iter()
            .filter(|a| a.id != winner && a.race.as_deref() == Some(&race));
        let mut failed = None;
        for other in others {
            if let Err(e) = self.discard(&other.id) {
                failed = Some(e);
            }
        }
        failed.map_or(Ok(()), Err)
    }

    /// Stops an agent and archives it without its worktree.
    fn discard(self: &Arc<Self>, id: &str) -> Result<()> {
        self.kill_agent(id);
        // git can't remove a folder the process is still writing to.
        self.wait_exit(id);
        // What it spent stays in the reports.
        if let Err(e) = self.read_spend(id) {
            eprintln!("orpheus: reading the spend of {id}: {e:#}");
        }
        self.archive_agent(id, true, true)
    }

    fn wait_exit(&self, id: &str) {
        let deadline = std::time::Instant::now() + KILL_WAIT;
        while self.agent(id).is_ok_and(|a| a.state != AgentState::Exited)
            && std::time::Instant::now() < deadline
        {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Starts an exited agent again, continuing its conversation.
    pub fn resume_agent(self: &Arc<Self>, id: &str) -> Result<Agent> {
        self.resume_with(id, "")
    }

    /// Resumes the conversation with something to do, when there is a prompt.
    fn resume_with(self: &Arc<Self>, id: &str, prompt: &str) -> Result<Agent> {
        let mut agent = self.agent(id)?;
        if agent.state != AgentState::Exited {
            bail!("the agent is still running");
        }
        let limit = self.max_live_agents();
        if self.running() >= limit {
            bail!("limit of {limit} running agents reached");
        }
        if !Path::new(&agent.cwd).is_dir() {
            bail!("the folder {} no longer exists", agent.cwd);
        }
        let session = match agent.kind {
            AgentKind::Shell => None,
            _ => Some(
                agent
                    .session_id
                    .clone()
                    .context("there is no saved conversation to resume")?,
            ),
        };
        // A bot deleted in the meantime resumes without its system prompt.
        let system = agent
            .bot
            .as_deref()
            .and_then(|name| bots::load(&self.config.bots_dir, name).ok())
            .map(|b| b.system_prompt());
        agent.state = match agent.kind {
            AgentKind::Claude => AgentState::Starting,
            AgentKind::Codex | AgentKind::OpenCode | AgentKind::Antigravity
                if !prompt.is_empty() =>
            {
                AgentState::Working
            }
            _ => AgentState::Idle,
        };
        agent.state_since = now_ms();
        agent.exit_code = None;
        agent.waiting_on = None;
        agent.question = None;
        agent.last_message.clear();
        agent.setup = None;
        self.spawn_process(&agent, prompt, system.as_deref(), session.as_deref(), None)?;
        Ok(agent)
    }

    /// Puts the agent's process in a terminal and records the agent.
    fn spawn_process(
        self: &Arc<Self>,
        agent: &Agent,
        prompt: &str,
        system_prompt: Option<&str>,
        resume: Option<&str>,
        setup: Option<&str>,
    ) -> Result<()> {
        let id = agent.id.clone();
        let kind = agent.kind;
        let launch = Launch {
            kind,
            agent_id: &id,
            prompt,
            system_prompt,
            brief: agent.saving && self.settings().saving.brief,
            cheap_explore: self.settings().cheap_explore,
            coordinator: agent.coordinator,
            worker: agent.parent.as_deref().map(|coordinator| Worker {
                coordinator,
                own_branch: agent.worktree.is_some(),
            }),
            model: agent.model.as_deref(),
            effort: agent.effort.as_deref(),
            resume,
            cli: &self.cli,
            cwd: Path::new(&agent.cwd),
            data_dir: &self.config.data_dir,
        };
        let (program, args) = launch::command(&self.config.programs, launch)?;
        let provider_env = launch::environment(&launch)?;
        let token = uuid::Uuid::new_v4().to_string();
        let path = agent_path(&self.config.data_dir.join("bin"));
        let (program, args) = match setup {
            Some(_) => launch::after_setup(program, args),
            None => (program, args),
        };
        let mut env = vec![
            ("ORPHEUS_HOOK_URL".to_string(), self.url().to_string()),
            ("ORPHEUS_TOKEN".to_string(), token.clone()),
            ("ORPHEUS_AGENT_ID".to_string(), id.clone()),
            ("PATH".to_string(), path),
        ];
        env.extend(provider_env);
        if let Some(command) = setup {
            env.push(("ORPHEUS_SETUP".into(), command.to_string()));
            env.push((
                "ORPHEUS_CLI".into(),
                if cfg!(windows) {
                    self.cli_sh.to_string_lossy().replace('\\', "/")
                } else {
                    self.cli_sh.to_string_lossy().into_owned()
                },
            ));
        }

        // Holds the state until the process is in the map: the callbacks wait.
        let mut inner = self.inner.lock().unwrap();
        if inner
            .agents
            .get(&id)
            .is_some_and(|a| a.state != AgentState::Exited)
        {
            bail!("the agent is already running");
        }
        let (weak_out, out_id) = (Arc::downgrade(self), id.clone());
        let (weak_exit, exit_id) = (Arc::downgrade(self), id.clone());
        let pty = Pty::spawn(
            Spawn {
                program: &program,
                args: &args,
                cwd: &agent.cwd,
                env: &env,
            },
            move || {
                if let Some(hub) = weak_out.upgrade() {
                    hub.on_output(&out_id);
                }
            },
            move |code| {
                if let Some(hub) = weak_exit.upgrade() {
                    hub.on_exit(&exit_id, code);
                }
            },
        )?;
        inner.live.insert(
            id.clone(),
            Live {
                pty,
                token,
                last_output: now_ms(),
                hooked: false,
            },
        );
        inner.agents.insert(id.clone(), agent.clone());
        drop(inner);
        self.persist(agent);

        // Codex runs its first hook with the first prompt, so only then is the
        // silence meaningful.
        if setup.is_none()
            && (kind == AgentKind::Claude
                || (matches!(
                    kind,
                    AgentKind::Codex | AgentKind::OpenCode | AgentKind::Antigravity
                ) && !prompt.is_empty()))
        {
            self.expect_hooks(id);
        }
        Ok(())
    }

    fn expect_hooks(self: &Arc<Self>, id: String) {
        let weak = Arc::downgrade(self);
        std::thread::spawn(move || {
            std::thread::sleep(STARTUP_GRACE);
            if let Some(hub) = weak.upgrade() {
                hub.check_startup(&id);
            }
        });
    }

    // ----- project setup -----

    /// The project's `.orpheus.toml`, if the user approved what it runs.
    fn approved_config(&self, project: &str) -> Result<ProjectConfig> {
        let config = project_config::load(Path::new(project))?;
        let commands = config.commands();
        if commands != Commands::default()
            && commands != self.store.lock().unwrap().trusted_commands(project)?
        {
            bail!(
                "the commands in {} are not trusted yet: approve them on a new task",
                project_config::FILE
            );
        }
        project_config::check(Path::new(project), &config)?;
        Ok(config)
    }

    /// What the project would run, and whether the user already approved it.
    pub fn project_setup(&self, project: &str) -> Result<ProjectSetup> {
        let commands = project_config::load(Path::new(project))?.commands();
        let trusted = commands == Commands::default()
            || commands == self.store.lock().unwrap().trusted_commands(project)?;
        Ok(ProjectSetup { commands, trusted })
    }

    /// Approves exactly the commands the user was shown.
    pub fn trust_project(&self, project: &str, commands: &Commands) -> Result<()> {
        self.store.lock().unwrap().trust_commands(project, commands)
    }

    /// The setup reports: nothing when it is retried, otherwise its exit code.
    pub fn setup_status(self: &Arc<Self>, id: &str, code: Option<u32>) {
        let Ok(agent) = self.agent(id) else {
            return;
        };
        if agent.setup.is_none() {
            return;
        }
        // Without a prompt there is no title, and Codex waits for one.
        let prompted = !agent.title.is_empty();
        self.update(id, |a| match code {
            None => {
                a.setup = Some(Setup::Running);
                a.state = AgentState::Starting;
                a.last_message = "Running the setup".into();
            }
            Some(0) => {
                a.setup = None;
                a.state = match a.kind {
                    AgentKind::Claude => AgentState::Starting,
                    AgentKind::Codex | AgentKind::OpenCode | AgentKind::Antigravity if prompted => {
                        AgentState::Working
                    }
                    _ => AgentState::Idle,
                };
                a.last_message.clear();
            }
            Some(code) => {
                a.setup = Some(Setup::Failed);
                a.state = AgentState::NeedsYou;
                a.last_message = format!("Setup failed (exit {code}): check the terminal");
            }
        });
        if code == Some(0)
            && (agent.kind == AgentKind::Claude
                || (matches!(
                    agent.kind,
                    AgentKind::Codex | AgentKind::OpenCode | AgentKind::Antigravity
                ) && prompted))
        {
            self.expect_hooks(id.to_string());
        }
    }

    /// With no hook after a while, Claude is usually on a confirmation screen
    /// (trust the folder, login) that only the user can get past.
    fn check_startup(self: &Arc<Self>, id: &str) {
        let hooked = self
            .inner
            .lock()
            .unwrap()
            .live
            .get(id)
            .is_none_or(|l| l.hooked);
        if !hooked {
            self.update(id, |a| {
                let (waiting, message) = match a.kind {
                    AgentKind::Codex => (
                        AgentState::Working,
                        "Check the terminal: Codex may be asking you to trust the Orpheus hooks",
                    ),
                    _ => (
                        AgentState::Starting,
                        "No response from the agent: check the terminal",
                    ),
                };
                if a.state == waiting {
                    a.state = AgentState::NeedsYou;
                    a.last_message = message.into();
                }
            });
        }
    }

    /// Stopping a coordinator stops its workers too.
    pub fn kill_agent(self: &Arc<Self>, id: &str) {
        for worker in self.workers_of(id) {
            self.hush(&worker.id);
            self.kill_agent(&worker.id);
        }
        let (pty, setting_up) = {
            let inner = self.inner.lock().unwrap();
            (
                inner.live.get(id).map(|l| l.pty.clone()),
                inner.agents.get(id).is_some_and(|a| a.setup.is_some()),
            )
        };
        if let Some(pty) = pty {
            if setting_up {
                pty.hang_up();
            }
            pty.kill();
        }
    }

    /// Removes the card from the board. The worktree only goes if asked and clean.
    pub fn archive_agent(
        self: &Arc<Self>,
        id: &str,
        remove_worktree: bool,
        force: bool,
    ) -> Result<()> {
        let agent = self.agent(id)?;
        let stop = || {
            if agent.state != AgentState::Exited {
                self.escalate(id, "was archived");
            }
            self.kill_agent(id);
        };
        let mut stopped = false;
        // Kill only after git agrees to remove: if it refuses, the agent keeps running.
        // Windows cannot delete the folder a process works in, so there the agent
        // stops first; `run_archive` has already refused a tree with changes.
        if remove_worktree && let Some(dir) = &agent.worktree {
            self.run_archive(&agent.project, Path::new(dir), force)?;
            if cfg!(windows) {
                stop();
                stopped = true;
            }
            worktree::remove(Path::new(&agent.project), Path::new(dir), force)?;
        }
        if !stopped {
            stop();
        }
        {
            let mut inner = self.inner.lock().unwrap();
            inner.agents.remove(id);
            inner.live.remove(id);
            inner.queues.remove(id);
            inner.pending.remove(id);
        }
        self.store.lock().unwrap().archive_agent(id)?;
        self.emit(HubEvent::Removed { id: id.to_string() });
        Ok(())
    }

    /// The project's `archive` command. When forced, the removal goes on without it.
    fn run_archive(&self, project: &str, dir: &Path, force: bool) -> Result<()> {
        if !dir.is_dir() {
            return Ok(());
        }
        // git would refuse the removal, so the command must not have run by then.
        if !force && !worktree::uncommitted(dir)?.is_empty() {
            bail!("the worktree has uncommitted changes");
        }
        let ran = project_config::load(Path::new(project)).and_then(|config| {
            let Some(command) = &config.archive else {
                return Ok(());
            };
            if !self.project_setup(project)?.trusted {
                bail!("the command is not trusted yet");
            }
            project_config::run(command, dir, ARCHIVE_WAIT)
        });
        match ran {
            Err(e) if force => eprintln!("orpheus: archive command of {project}: {e:#}"),
            Err(e) => bail!("the archive command did not run: {e:#}"),
            Ok(()) => {}
        }
        Ok(())
    }

    /// Brings back an archived card, already exited. Does not recreate a removed worktree.
    pub fn unarchive_agent(&self, id: &str) -> Result<()> {
        let mut agent = self.store.lock().unwrap().unarchive_agent(id)?;
        agent.state = AgentState::Exited;
        agent.subagents = 0;
        agent.waiting_on = None;
        agent.question = None;
        self.inner
            .lock()
            .unwrap()
            .agents
            .insert(id.to_string(), agent.clone());
        self.persist(&agent);
        Ok(())
    }

    /// Archived cards, the most recent task first.
    pub fn archived(&self) -> Result<Vec<Archived>> {
        let mut agents = self.store.lock().unwrap().archived_agents()?;
        agents.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        Ok(agents
            .into_iter()
            .map(|agent| Archived {
                worktree_exists: agent
                    .worktree
                    .as_ref()
                    .is_some_and(|dir| Path::new(dir).is_dir()),
                agent,
            })
            .collect())
    }

    /// Uncommitted files in the agent's worktree.
    pub fn uncommitted(&self, id: &str) -> Result<Vec<String>> {
        match self.agent(id)?.worktree {
            Some(dir) => worktree::uncommitted(Path::new(&dir)),
            None => Ok(Vec::new()),
        }
    }

    pub fn shutdown(&self) {
        self.closing.store(true, Ordering::Relaxed);
        self.end_terminals();
        let ptys: Vec<_> = {
            let inner = self.inner.lock().unwrap();
            inner
                .live
                .iter()
                .map(|(id, l)| {
                    let setting_up = inner.agents.get(id).is_some_and(|a| a.setup.is_some());
                    (l.pty.clone(), setting_up)
                })
                .collect()
        };
        for (pty, setting_up) in ptys {
            if setting_up {
                pty.hang_up();
            }
            pty.kill();
        }
    }

    // ----- terminal -----

    fn pty(&self, id: &str) -> Result<Arc<Pty>> {
        self.inner
            .lock()
            .unwrap()
            .live
            .get(id)
            .map(|l| l.pty.clone())
            .or_else(|| self.terminal_pty(id))
            .ok_or_else(|| anyhow!("the agent is not running"))
    }

    pub fn attach(&self, id: &str, sink: Sink) -> Result<u64> {
        Ok(self.pty(id)?.attach(sink))
    }

    pub fn detach(&self, id: &str, sink: u64) {
        if let Ok(pty) = self.pty(id) {
            pty.detach(sink);
        }
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<()> {
        self.pty(id)?.resize(cols.max(2), rows.max(2))
    }

    /// User keystrokes. Covers what the hooks don't report.
    pub fn input(self: &Arc<Self>, id: &str, data: &str) -> Result<()> {
        if let Some(pty) = self.terminal_pty(id) {
            return pty.write(data.as_bytes());
        }
        self.pty(id)?.write(data.as_bytes())?;
        // Enter, Esc or a number in the terminal answers the dialog there.
        let answers = matches!(data, "\r" | "\x1b" | "\x03")
            || (data.len() == 1 && data.as_bytes()[0].is_ascii_digit());
        if answers {
            self.drop_pending(id);
        }
        let agent = self.agent(id)?;
        // Keys typed during the setup say nothing about the agent.
        if agent.setup.is_some() {
            return Ok(());
        }
        let kind = agent.kind;
        // Esc or Ctrl+C interrupt the turn without firing Stop.
        if (data == "\x1b" || data == "\x03") && kind != AgentKind::Shell {
            self.update(id, |a| {
                if matches!(a.state, AgentState::Working | AgentState::NeedsYou) {
                    a.state = AgentState::Idle;
                }
            });
        } else if data.ends_with('\r') && kind == AgentKind::Codex && !self.hooked(id) {
            // Without trusted hooks Codex only reports the end of a turn.
            self.update(id, |a| {
                if a.state != AgentState::Exited {
                    a.state = AgentState::Working;
                }
            });
        }
        Ok(())
    }

    /// Whether the agent's hooks have run.
    fn hooked(&self, id: &str) -> bool {
        self.inner
            .lock()
            .unwrap()
            .live
            .get(id)
            .is_some_and(|l| l.hooked)
    }

    /// The user left the screen of a finished agent: the card moves to Idle.
    pub fn mark_seen(self: &Arc<Self>, id: &str) {
        self.update(id, |a| {
            if a.state == AgentState::Done {
                a.state = AgentState::Idle;
            }
        });
    }

    fn on_output(self: &Arc<Self>, id: &str) {
        let wake = {
            let mut inner = self.inner.lock().unwrap();
            if let Some(live) = inner.live.get_mut(id) {
                live.last_output = now_ms();
            }
            inner
                .agents
                .get(id)
                .is_some_and(|a| a.kind == AgentKind::Shell && a.state == AgentState::Idle)
        };
        if wake {
            self.update(id, |a| a.state = AgentState::Working);
        }
    }

    fn quiet_shells(self: &Arc<Self>) {
        let now = now_ms();
        let quiet: Vec<String> = {
            let inner = self.inner.lock().unwrap();
            inner
                .agents
                .values()
                .filter(|a| a.kind == AgentKind::Shell && a.state == AgentState::Working)
                .filter(|a| {
                    inner
                        .live
                        .get(&a.id)
                        .is_some_and(|l| now.saturating_sub(l.last_output) > SHELL_QUIET_MS)
                })
                .map(|a| a.id.clone())
                .collect()
        };
        for id in quiet {
            self.update(&id, |a| a.state = AgentState::Idle);
        }
    }

    fn on_exit(self: &Arc<Self>, id: &str, code: u32) {
        self.update(id, |a| {
            a.state = AgentState::Exited;
            a.setup = None;
            a.exit_code = Some(code);
            a.subagents = 0;
            a.waiting_on = None;
        });
        self.drop_pending(id);
        // The buffer stays available for rereading; only the queue stops making sense.
        self.inner.lock().unwrap().queues.remove(id);
        self.refresh_spend(id);
        if !self.closing.load(Ordering::Relaxed) {
            self.escalate(id, "exited");
        }
    }

    fn refresh_diffs(self: &Arc<Self>) {
        let targets: Vec<(String, String, String)> = {
            let inner = self.inner.lock().unwrap();
            inner
                .agents
                .values()
                .filter(|a| a.state != AgentState::Exited)
                .filter_map(|a| Some((a.id.clone(), a.cwd.clone(), a.base.clone()?)))
                .collect()
        };
        for (id, cwd, base) in targets {
            self.refresh_diff(&id, &cwd, &base);
        }
    }

    fn refresh_diff(self: &Arc<Self>, id: &str, cwd: &str, base: &str) {
        if let Ok(files) = git_diff::stats(Path::new(cwd), base) {
            let added = files.iter().map(|f| f.added).sum();
            let removed = files.iter().map(|f| f.removed).sum();
            self.update(id, |a| {
                a.added = added;
                a.removed = removed;
            });
        }
    }

    // ----- spend -----

    /// Reads the new part of the transcript in the background: it can be large.
    fn refresh_spend(self: &Arc<Self>, id: &str) {
        let (hub, id) = (self.clone(), id.to_string());
        std::thread::spawn(move || {
            if let Err(e) = hub.read_spend(&id) {
                eprintln!("orpheus: reading the spend of {id}: {e:#}");
            }
        });
    }

    fn read_spend(self: &Arc<Self>, id: &str) -> Result<()> {
        let _one = self.scanning.lock().unwrap();
        let agent = self.agent(id)?;
        if agent.kind == AgentKind::OpenCode {
            let Some(session) = agent.session_id.clone().filter(|s| !s.is_empty()) else {
                return Ok(());
            };
            let used = spend::opencode_spend(&session);
            let total = spend::sum(&used, None, &self.settings().prices);
            self.update(id, |a| {
                a.spend = used;
                a.total = total;
            });
            return Ok(());
        }
        let Some(transcript) = &agent.transcript_path else {
            return Ok(());
        };
        let mut scan = self.store.lock().unwrap().scan(id)?;
        let mut used = agent.spend;
        if let Some(usage) = spend::scan(&mut scan, &mut used, Path::new(transcript)) {
            self.keep_limits(|limits| limits.read(usage));
        }
        let total = spend::sum(&used, None, &self.settings().prices);
        self.update(id, |a| {
            a.spend = used;
            a.total = total;
        });
        self.store.lock().unwrap().save_scan(id, &scan)
    }

    /// Totals from the hour `since` on, archived agents included. `saving` keeps
    /// only the tasks that did, or did not, save tokens.
    pub fn spend_report(&self, since: Option<&str>, saving: Option<bool>) -> Result<SpendReport> {
        let prices = self.settings().prices;
        let archived = self.store.lock().unwrap().archived_agents()?;
        let live = self.agents();
        let mut report = SpendReport::default();
        let mut projects = BTreeMap::<String, Sum>::new();
        let mut bots = BTreeMap::<String, Sum>::new();
        let all = live
            .iter()
            .map(|a| (a, false))
            .chain(archived.iter().map(|a| (a, true)));
        let parents: HashMap<&str, &str> = all
            .clone()
            .filter_map(|(a, _)| Some((a.id.as_str(), a.parent.as_deref()?)))
            .collect();
        let mut teams = HashMap::<String, Sum>::new();
        let mut days = BTreeMap::<String, Sum>::new();
        for (agent, archived) in all {
            let sum = spend::sum(&agent.spend, since, &prices);
            if sum.is_empty() || saving.is_some_and(|s| s != agent.saving) {
                continue;
            }
            report.total.add(&sum);
            for (day, part) in spend::sum_by_day(&agent.spend, since, &prices) {
                days.entry(day).or_default().add(&part);
            }
            // A worker counts for every coordinator above it.
            let mut id = agent.id.as_str();
            while let Some(lead) = parents.get(id) {
                teams.entry(lead.to_string()).or_default().add(&sum);
                id = lead;
            }
            projects.entry(agent.project.clone()).or_default().add(&sum);
            if let Some(bot) = &agent.bot {
                bots.entry(bot.clone()).or_default().add(&sum);
            }
            report.tasks.push(TaskSpend {
                id: agent.id.clone(),
                title: agent.title.clone(),
                who: agent
                    .bot
                    .clone()
                    .unwrap_or_else(|| format!("{:?}", agent.kind).to_lowercase()),
                project: agent.project.clone(),
                archived,
                saving: agent.saving,
                sum,
                team: None,
            });
        }
        for task in &mut report.tasks {
            task.team = teams.remove(&task.id).map(|mut team| {
                team.add(&task.sum);
                team
            });
        }
        report.days = days
            .into_iter()
            .map(|(name, sum)| SpendRow { name, sum })
            .collect();
        report.projects = ranked(projects);
        report.bots = ranked(bots);
        report.tasks.sort_by(|a, b| b.sum.usd.total_cmp(&a.sum.usd));
        Ok(report)
    }

    // ----- plan limits -----

    pub fn usage(&self) -> Vec<Usage> {
        self.limits.lock().unwrap().all()
    }

    fn refresh_opencode_usage(&self) {
        let program = &self.config.programs.opencode;
        let (target, leading) = crate::platform::launch_target(program);
        let Ok(output) = std::process::Command::new(target)
            .args(leading)
            .args([
                "api",
                "--standalone",
                "GET",
                "/api/experimental/usage/limits",
            ])
            .current_dir(&self.config.data_dir)
            .output()
        else {
            return;
        };
        if !output.status.success() {
            return;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        if let Some(usage) = usage::opencode(&text, now_ms()) {
            self.keep_limits(|limits| limits.read(usage));
        }
    }

    fn refresh_antigravity_usage(&self) {
        let program = &self.config.programs.antigravity;
        let (target, leading) = crate::platform::launch_target(program);
        let Ok(output) = std::process::Command::new(target)
            .args(leading)
            .args(["usage", "--json"])
            .current_dir(&self.config.data_dir)
            .output()
        else {
            return;
        };
        if !output.status.success() {
            return;
        }
        let text = String::from_utf8_lossy(&output.stdout);
        if let Some(usage) = usage::antigravity(&text, now_ms()) {
            self.keep_limits(|limits| limits.read(usage));
        }
    }

    /// The `rate_limits` an agent's status line was given.
    pub(crate) fn report_limits(&self, id: &str, rate_limits: &serde_json::Value) {
        let windows = usage::claude_windows(rate_limits);
        self.keep_limits(|limits| limits.report(id, windows, now_ms()));
    }

    /// The `context_window` an agent's status line was given.
    pub(crate) fn report_context(self: &Arc<Self>, id: &str, context_window: &serde_json::Value) {
        let percent = context_window["used_percentage"]
            .as_f64()
            .map(|p| p.round().clamp(0.0, 100.0) as u8);
        if percent.is_some() {
            self.update(id, |a| a.context_percent = percent);
        }
    }

    fn keep_limits(&self, change: impl FnOnce(&mut Limits) -> bool) {
        let usage = {
            let mut limits = self.limits.lock().unwrap();
            if !change(&mut limits) {
                return;
            }
            if let Err(e) = limits.save(&self.config.data_dir) {
                eprintln!("orpheus: {e:#}");
            }
            limits.all()
        };
        self.emit(HubEvent::Usage { usage });
    }

    // ----- hooks and messages -----

    pub(crate) fn agent_for_token(&self, token: &str) -> Option<String> {
        let inner = self.inner.lock().unwrap();
        inner
            .live
            .iter()
            .find(|(_, l)| l.token == token)
            .map(|(id, _)| id.clone())
    }

    pub fn url(&self) -> &str {
        self.server_url.get().map_or("", String::as_str)
    }

    pub fn handle_hook(self: &Arc<Self>, id: &str, event: &HookEvent) {
        // Codex's `notify` also ends a turn, but it is not a hook: once the hooks
        // run, a late one would mark a busy agent as done.
        let notify = event.hook_event_name == "agent-turn-complete";
        if let Some(live) = self.inner.lock().unwrap().live.get_mut(id) {
            if notify && live.hooked {
                return;
            }
            live.hooked |= !notify;
        }
        // What happened in the terminal invalidates questions still open on screen.
        match event.hook_event_name.as_str() {
            "Stop" | "UserPromptSubmit" => self.drop_pending(id),
            "PostToolUse" | "PostToolUseFailure" => {
                let tool = event.tool_name.as_deref().unwrap_or_default();
                self.retain_pending(id, |p| p.tool != tool || p.input != event.tool_input);
            }
            _ => {}
        }
        self.update(id, |a| status::apply(a, event));
        self.show_question(id);
        if event.hook_event_name == "Stop" {
            self.refresh_spend(id);
            if let Ok(a) = self.agent(id)
                && let Some(base) = &a.base
            {
                self.refresh_diff(id, &a.cwd, base);
            }
        }
        if matches!(
            event.hook_event_name.as_str(),
            "Stop" | "agent-turn-complete"
        ) {
            self.after_turn(id);
        }
    }

    // ----- questions, instructions and pause -----

    /// Called by the permission hook: waits for the user and returns the decision.
    /// `None` leaves the request to the terminal dialog.
    pub fn ask(self: &Arc<Self>, id: &str, event: &HookEvent) -> Option<serde_json::Value> {
        self.handle_hook(id, event);
        let tool = event.tool_name.clone()?;
        let question_id = uuid::Uuid::new_v4().to_string();
        let question = question::from_request(question_id.clone(), &tool, &event.tool_input)?;
        let (reply, wait) = mpsc::channel();
        {
            let mut inner = self.inner.lock().unwrap();
            if !inner.live.contains_key(id) {
                return None;
            }
            inner
                .pending
                .entry(id.to_string())
                .or_default()
                .push(Pending {
                    question,
                    tool,
                    input: event.tool_input.clone(),
                    reply,
                });
        }
        self.show_question(id);
        let decision = wait.recv_timeout(ASK_WAIT).ok();
        if decision.is_none() {
            self.retain_pending(id, |p| p.question.id != question_id);
        }
        decision
    }

    /// Attaches the oldest still-open question to the agent.
    fn show_question(self: &Arc<Self>, id: &str) {
        let next = self
            .inner
            .lock()
            .unwrap()
            .pending
            .get(id)
            .and_then(|list| list.first())
            .map(|p| p.question.clone());
        self.update(id, |a| {
            if next.is_some() && a.state != AgentState::Exited {
                a.state = AgentState::NeedsYou;
            }
            a.question = next;
        });
    }

    fn retain_pending(self: &Arc<Self>, id: &str, keep: impl Fn(&Pending) -> bool) {
        if let Some(list) = self.inner.lock().unwrap().pending.get_mut(id) {
            list.retain(keep);
        }
        self.show_question(id);
    }

    fn drop_pending(self: &Arc<Self>, id: &str) {
        self.retain_pending(id, |_| false);
    }

    pub fn answer(self: &Arc<Self>, id: &str, answer: Answer) -> Result<()> {
        {
            let mut inner = self.inner.lock().unwrap();
            let list = inner
                .pending
                .get_mut(id)
                .context("this question was already answered")?;
            let at = list
                .iter()
                .position(|p| p.question.id == answer.question_id)
                .context("this question was already answered")?;
            let p = &list[at];
            if !answer.release {
                let decision = question::decision(&p.question, &p.input, &answer)
                    .context("invalid answer for this question")?;
                p.reply
                    .send(decision)
                    .context("the agent is no longer waiting")?;
            }
            // Dropping the sender ends the hook with no decision.
            list.remove(at);
        }
        self.update(id, |a| {
            // Released, the agent is still waiting, now in the terminal.
            if !answer.release {
                a.state = AgentState::Working;
                a.last_message.clear();
            }
            a.question = None;
        });
        self.show_question(id);
        Ok(())
    }

    /// Free text for an agent, as if the user typed it in the terminal. An
    /// exited Claude is resumed with it.
    pub fn instruct(self: &Arc<Self>, id: &str, text: &str) -> Result<()> {
        let text = sanitize(text.trim());
        if text.is_empty() {
            bail!("write the instruction");
        }
        let agent = self.agent(id)?;
        if agent.state == AgentState::Exited
            && matches!(
                agent.kind,
                AgentKind::Claude | AgentKind::OpenCode | AgentKind::Antigravity
            )
        {
            self.resume_with(id, &text)?;
            return Ok(());
        }
        // With a dialog open the text becomes the answer: pasting it would confirm the selected option.
        if let Some(q) = agent.question {
            let allow = (q.kind == QuestionKind::Permission).then_some(false);
            return self.answer(
                id,
                Answer {
                    question_id: q.id,
                    allow,
                    choice: None,
                    message: Some(text),
                    release: false,
                },
            );
        }
        if agent.setup.is_some() {
            bail!("the setup has not finished: check the terminal");
        }
        if agent.state == AgentState::NeedsYou {
            bail!("there is an open dialog: answer it in the terminal");
        }
        let pty = self.pty(id)?;
        if agent.kind != AgentKind::Shell {
            self.update(id, |a| a.state = AgentState::Working);
        }
        paste(pty, text, agent.kind != AgentKind::Shell);
        Ok(())
    }

    pub fn pause(self: &Arc<Self>, id: &str) -> Result<()> {
        if self.agent(id)?.kind == AgentKind::Shell {
            bail!("a terminal cannot be paused");
        }
        self.input(id, "\x1b")
    }

    // ----- merge -----

    pub fn merge_plan(&self, id: &str) -> Result<MergePlan> {
        let a = self.agent(id)?;
        let tree = a.worktree.context("this agent has no worktree")?;
        let branch = a.branch.context("this agent has no branch")?;
        let base = a
            .base_branch
            .context("the base branch of this agent is unknown")?;
        merge::plan(Path::new(&a.project), Path::new(&tree), &branch, &base)
    }

    pub fn pr_draft(&self, id: &str) -> Result<PrDraft> {
        let a = self.agent(id)?;
        let branch = a.branch.context("this agent has no branch")?;
        let base = a
            .base_branch
            .context("the base branch of this agent is unknown")?;
        let closes = a.issue.map(|i| i.number);
        merge::pr_draft(
            Path::new(&a.project),
            &branch,
            &base,
            &a.last_message,
            closes,
        )
    }

    pub fn create_pr(&self, id: &str, title: &str, body: &str, draft: bool) -> Result<String> {
        let plan = self.merge_plan(id)?;
        let project = self.agent(id)?.project;
        merge::create_pr(Path::new(&project), &plan, title, body, draft)
    }

    /// Rebuilds the plan and only proceeds if it is the one the user confirmed.
    pub fn merge(&self, id: &str, pr: Option<u64>, head: &str, method: Method) -> Result<()> {
        let plan = self.merge_plan(id)?;
        if plan.pr != pr || plan.head != head {
            bail!("the branch changed since you confirmed; check again");
        }
        let project = self.agent(id)?.project;
        merge::execute(Path::new(&project), &plan, method)
    }

    pub fn issues(&self, project: &str, search: &str) -> Result<Vec<Issue>> {
        github::issues(&self.config.programs.gh, Path::new(project), search)
    }

    // ----- pull request feedback -----

    /// The open pull request of the task's branch, marking what was already sent.
    pub fn pr_status(&self, id: &str) -> Result<Option<PrStatus>> {
        let agent = self.agent(id)?;
        let branch = agent.branch.context("this agent has no branch")?;
        let program = &self.config.programs.gh;
        let mut status = github::pr_status(program, Path::new(&agent.project), &branch)?;
        if let Some(status) = &mut status {
            let sent = |key: &String| agent.pr_sent.contains(key);
            status.checks.iter_mut().for_each(|c| c.sent = sent(&c.key));
            status
                .comments
                .iter_mut()
                .for_each(|c| c.sent = sent(&c.key));
        }
        Ok(status)
    }

    /// Sends the picked checks and comments as one instruction, resuming an
    /// agent that has exited.
    pub fn send_pr_feedback(self: &Arc<Self>, id: &str, keys: &[String]) -> Result<()> {
        let agent = self.agent(id)?;
        if agent.kind == AgentKind::Shell {
            bail!("a terminal takes no instructions");
        }
        // Pasted over a dialog, the text would be taken as its answer.
        if agent.question.is_some() || agent.state == AgentState::NeedsYou {
            bail!("answer the agent's question first");
        }
        let status = self
            .pr_status(id)?
            .context("there is no open pull request")?;
        let repo = Path::new(&agent.project);
        let program = &self.config.programs.gh;
        let failed: Vec<_> = status
            .checks
            .iter()
            .filter(|c| c.outcome == CheckOutcome::Failed && keys.contains(&c.key))
            .collect();
        let comments: Vec<_> = status
            .comments
            .iter()
            .filter(|c| keys.contains(&c.key))
            .collect();
        if failed.is_empty() && comments.is_empty() {
            bail!("pick a failed check or a comment; the pull request may have changed");
        }
        let checks: Vec<Logged> = failed
            .iter()
            .map(|c| Logged {
                check: c.name.clone(),
                url: c.url.clone(),
                // Without the log the link still goes.
                log: c
                    .job
                    .and_then(|job| github::failed_log(program, repo, job).ok())
                    .unwrap_or_default(),
            })
            .collect();
        let text = github::feedback_text(status.number, &checks, &comments);
        if agent.state == AgentState::Exited {
            self.resume_with(id, &sanitize(&text))?;
        } else {
            self.instruct(id, &text)?;
        }
        let sent: Vec<String> = failed
            .iter()
            .map(|c| c.key.clone())
            .chain(comments.iter().map(|c| c.key.clone()))
            .collect();
        self.update(id, |a| {
            a.pr_sent.retain(|k| !sent.contains(k));
            a.pr_sent.extend(sent);
        });
        Ok(())
    }

    // ----- bots -----

    pub fn save_bot(&self, spec: &BotSpec, create: bool) -> Result<()> {
        bots::save(&self.config.bots_dir, spec, create)
    }

    pub fn save_bot_doc(&self, name: &str, file: &str, content: &str) -> Result<()> {
        bots::save_doc(&self.config.bots_dir, name, file, content)
    }

    pub fn remove_bot(&self, name: &str) -> Result<()> {
        let trash = self.config.bots_dir.with_file_name("deleted-bots");
        bots::remove(&self.config.bots_dir, &trash, name)
    }

    fn persist(&self, agent: &Agent) {
        if let Err(e) = self.store.lock().unwrap().save_agent(agent) {
            eprintln!("orpheus: could not save the agent: {e:#}");
        }
        self.emit(HubEvent::Agent {
            agent: Box::new(agent.clone()),
        });
    }

    /// Applies a change; if it ends a turn, delivers the next message.
    fn update(self: &Arc<Self>, id: &str, change: impl FnOnce(&mut Agent)) {
        let (agent, became_free) = {
            let mut inner = self.inner.lock().unwrap();
            let Some(agent) = inner.agents.get_mut(id) else {
                return;
            };
            let before = serde_json::to_value(&*agent).ok();
            let was = agent.state;
            change(agent);
            if agent.state != was {
                agent.state_since = now_ms();
                agent.stuck_warned = false;
            }
            if serde_json::to_value(&*agent).ok() == before {
                return;
            }
            (agent.clone(), agent.state != was && is_free(agent.state))
        };
        self.persist(&agent);
        if became_free {
            self.deliver_next(id);
        }
    }

    fn deliver_next(self: &Arc<Self>, id: &str) {
        let (text, pty) = {
            let mut inner = self.inner.lock().unwrap();
            if !inner.agents.get(id).is_some_and(|a| is_free(a.state)) {
                return;
            }
            let Some(pty) = inner.live.get(id).map(|l| l.pty.clone()) else {
                return;
            };
            let Some(queue) = inner.queues.get_mut(id) else {
                return;
            };
            let Some(message) = queue.pop_front() else {
                return;
            };
            // Every turn re-reads the whole conversation, so the reports of several
            // workers that piled up go in together and cost one turn, not one each.
            let mut texts = vec![message.delivery_text()];
            if message.kind.is_report() {
                let (reports, rest): (VecDeque<Message>, VecDeque<Message>) = std::mem::take(queue)
                    .into_iter()
                    .partition(|m| m.kind.is_report());
                *queue = rest;
                texts.extend(reports.iter().map(Message::delivery_text));
            }
            let text = texts.join("\n\n");
            // Mark it busy right away, so a second message doesn't get in too.
            if let Some(a) = inner.agents.get_mut(id) {
                a.state = AgentState::Working;
                a.state_since = now_ms();
                if message.kind == MessageKind::Reply {
                    a.waiting_on = None;
                }
            }
            (text, pty)
        };
        if let Ok(a) = self.agent(id) {
            self.persist(&a);
        }
        paste(pty, text, true);
    }

    /// Sends a message from one agent to another, creating the recipient if needed.
    pub fn send(self: &Arc<Self>, from_id: &str, req: SendRequest) -> Result<Message> {
        if req.body.trim().is_empty() {
            bail!("the message is empty");
        }
        if matches!(req.kind, MessageKind::WorkerDone | MessageKind::Escalation) {
            bail!("use `orpheus worker done` to report");
        }
        if req.worktree.is_some() && req.kind != MessageKind::Handoff {
            bail!("--worktree only applies to a handoff");
        }
        let from = self.agent(from_id)?;
        let from_name = display_name(&from);
        let history = self.messages()?;

        let to_bot = req.to.strip_prefix("bot:");
        let existing: Option<(String, String)> = if let Some(to) = req.to.strip_prefix("agent:") {
            let thread = thread_between(&history, from_id, to);
            Some((to.to_string(), thread.unwrap_or_else(new_thread)))
        } else if req.to.is_empty() && req.kind == MessageKind::Reply {
            let q = history
                .iter()
                .rev()
                .find(|m| m.to_agent == from_id && m.kind == MessageKind::Question)
                .context("there is no question to reply to")?;
            Some((q.from_agent.clone(), q.thread.clone()))
        } else if let Some(name) = to_bot {
            if req.kind == MessageKind::Handoff {
                None
            } else {
                // Reuses the conversation this sender already has with the bot.
                let inner = self.inner.lock().unwrap();
                history.iter().rev().find_map(|m| {
                    let other = if m.from_agent == from_id {
                        &m.to_agent
                    } else if m.to_agent == from_id {
                        &m.from_agent
                    } else {
                        return None;
                    };
                    let a = inner.agents.get(other)?;
                    (a.bot.as_deref() == Some(name) && a.state != AgentState::Exited)
                        .then(|| (other.clone(), m.thread.clone()))
                })
            }
        } else {
            bail!("invalid recipient: use bot:<name> or agent:<id>");
        };

        let mut message = Message {
            id: 0,
            thread: String::new(),
            from_agent: from_id.to_string(),
            from_name,
            to_agent: String::new(),
            to_name: String::new(),
            kind: req.kind,
            subject: req.subject.clone(),
            body: req.body.clone(),
            created_at: now_ms(),
        };

        match existing {
            Some((to, thread)) => {
                let target = self.agent(&to)?;
                if target.state == AgentState::Exited {
                    bail!("the recipient has already exited");
                }
                let limit = self.max_thread_messages(from.saving || target.saving);
                if history.iter().filter(|m| m.thread == thread).count() >= limit {
                    bail!("the conversation exceeded {limit} messages; tell the user");
                }
                message.thread = thread;
                message.to_agent = to.clone();
                message.to_name = display_name(&target);
                self.record(&mut message)?;
                self.inner
                    .lock()
                    .unwrap()
                    .queues
                    .entry(to.clone())
                    .or_default()
                    .push_back(message.clone());
                self.mark_waiting(from_id, &message);
                self.deliver_next(&to);
            }
            None => {
                let name = to_bot.context("a new session can only be started with bot:<name>")?;
                if req.kind == MessageKind::Reply {
                    bail!("there is no open conversation with bot:{name}");
                }
                // The first message goes as the initial prompt of the new session.
                message.thread = new_thread();
                message.to_name = format!("bot:{name}");
                let target = self.create_agent(CreateAgent {
                    project: from.project.clone(),
                    bot: Some(name.to_string()),
                    prompt: message.delivery_text(),
                    // Work handed on by a saving agent keeps saving.
                    saving: from.saving.then_some(true),
                    worktree: req.worktree.is_some(),
                    branch: req.worktree.clone(),
                    cwd: Some(from.cwd.clone()),
                    ..Default::default()
                })?;
                message.to_agent = target.id.clone();
                self.record(&mut message)?;
                let title = if message.subject.is_empty() {
                    status::first_line(&message.body, 80)
                } else {
                    message.subject.clone()
                };
                self.update(&target.id, |a| a.title = title);
                self.mark_waiting(from_id, &message);
            }
        }
        Ok(message)
    }

    fn record(&self, message: &mut Message) -> Result<()> {
        message.id = self.store.lock().unwrap().add_message(message)?;
        self.emit(HubEvent::Message {
            message: Box::new(message.clone()),
        });
        Ok(())
    }

    fn mark_waiting(self: &Arc<Self>, from_id: &str, message: &Message) {
        if message.kind == MessageKind::Question {
            let who = message.to_name.clone();
            self.update(from_id, |a| a.waiting_on = Some(who));
        }
    }
}

/// Pastes the text and presses Enter, without blocking the caller.
fn paste(pty: Arc<Pty>, text: String, bracketed: bool) {
    std::thread::spawn(move || {
        let data = if bracketed {
            format!("\x1b[200~{text}\x1b[201~")
        } else {
            text
        };
        if pty.write(data.as_bytes()).is_ok() {
            // The TUI needs to process the paste before the Enter.
            std::thread::sleep(Duration::from_millis(300));
            let _ = pty.write(b"\r");
        }
    });
}

/// A request field left blank means "no choice".
/// `issue-<n>-<title>`, without repeating the number the title starts with.
fn issue_branch(number: u64, title: &str) -> String {
    let prefix = format!("#{number} ");
    let title = title.strip_prefix(&prefix).unwrap_or(title);
    format!("issue-{number}-{}", worktree::slug(title))
}

fn chosen(value: Option<String>) -> Option<String> {
    value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn is_free(state: AgentState) -> bool {
    matches!(state, AgentState::Done | AgentState::Idle)
}

fn new_thread() -> String {
    uuid::Uuid::new_v4().to_string()
}

fn thread_between(history: &[Message], a: &str, b: &str) -> Option<String> {
    history
        .iter()
        .rev()
        .find(|m| (m.from_agent == a && m.to_agent == b) || (m.from_agent == b && m.to_agent == a))
        .map(|m| m.thread.clone())
}

fn display_name(a: &Agent) -> String {
    match &a.bot {
        Some(bot) => format!("bot:{bot}"),
        None => format!("agent {}", a.id.chars().take(8).collect::<String>()),
    }
}

/// The `PATH` of the agents: our `bin` folder first, so they find `orpheus`.
fn agent_path(bin: &Path) -> String {
    let rest = std::env::var_os("PATH").unwrap_or_default();
    let all = std::iter::once(bin.to_path_buf()).chain(std::env::split_paths(&rest));
    std::env::join_paths(all)
        .map(|joined| joined.to_string_lossy().into_owned())
        .unwrap_or_else(|_| {
            let separator = if cfg!(windows) { ';' } else { ':' };
            format!("{}{separator}{}", bin.display(), rest.to_string_lossy())
        })
}

/// A fixed script avoids depending on a second installed binary. Returns the
/// one hooks run and the one `sh` runs, which are the same file on Unix. On
/// Windows hooks get `orpheus.cmd`, which every shell can start, and the agent's
/// Git Bash gets the `orpheus` script.
fn write_cli_script(bin: &Path, command: &[String]) -> Result<(PathBuf, PathBuf)> {
    // Git Bash reads `C:/x` and `C:\x` alike, but a backslash in single quotes
    // is not an escape: forward slashes keep the script plain.
    let sh_arg = |a: &String| {
        let a = if cfg!(windows) {
            a.replace('\\', "/")
        } else {
            a.clone()
        };
        format!("'{}'", a.replace('\'', r"'\''"))
    };
    let quoted: Vec<String> = command.iter().map(sh_arg).collect();
    let sh = bin.join("orpheus");
    std::fs::write(
        &sh,
        format!("#!/bin/sh\nexec {} \"$@\"\n", quoted.join(" ")),
    )?;
    crate::platform::make_executable(&sh)?;
    if !cfg!(windows) {
        return Ok((sh.clone(), sh));
    }
    let cmd = bin.join("orpheus.cmd");
    let line: Vec<String> = command
        .iter()
        .map(|a| format!("\"{}\"", a.replace('%', "%%")))
        .collect();
    std::fs::write(&cmd, format!("@{} %*\r\n", line.join(" ")))?;
    Ok((cmd, sh))
}
