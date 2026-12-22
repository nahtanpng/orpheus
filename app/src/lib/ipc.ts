import { Channel, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type AgentKind = "claude" | "codex" | "opencode" | "shell";
/** One program Orpheus needs and whether this machine has it. */
export interface Tool {
  name: string;
  found: boolean;
  version: string | null;
  /** Only for `gh`. */
  signed_in: boolean | null;
}

export type AgentState = "starting" | "needs_you" | "working" | "done" | "idle" | "exited";

export interface Commands {
  setup: string | null;
  archive: string | null;
}

export type ProjectSetup = Commands & { trusted: boolean };

export interface PrCheck {
  key: string;
  name: string;
  outcome: "passed" | "failed" | "pending" | "skipped";
  url: string;
  sent: boolean;
}

export interface PrComment {
  key: string;
  author: string;
  trusted: boolean;
  path: string | null;
  line: number | null;
  body: string;
  sent: boolean;
}

export interface PrStatus {
  number: number;
  url: string;
  head: string;
  checks: PrCheck[];
  comments: PrComment[];
}

export interface Branches {
  all: string[];
  current: string | null;
  /** The repository's main branch. */
  default: string | null;
  /** Merged or stale, listed apart. */
  older: string[];
}

export interface Model {
  /** What is passed to the CLI. */
  value: string;
  name: string;
  hint: string;
  /** `null` when the CLI doesn't say, empty when the model takes none. */
  efforts: string[] | null;
  /** Older models and pinned versions. */
  folded: boolean;
}

export interface Catalog {
  models: Model[];
  default_efforts: string[];
  source: "cli" | "built_in" | "missing";
  problem: string | null;
}

export interface IssueRef {
  number: number;
  url: string;
}

export type Issue = IssueRef & { title: string; body: string; labels: string[] };

export interface Automation {
  id: string;
  name: string;
  project: string;
  prompt: string;
  kind: AgentKind | null;
  bot: string | null;
  model: string | null;
  effort: string | null;
  saving: boolean | null;
  schedule: string;
  precheck: string | null;
  worktree: boolean;
  enabled: boolean;
  since: number;
  last_run_at: number | null;
}

export interface AutomationRun {
  at: number;
  status: "ran" | "skipped_precheck" | "skipped_running" | "skipped_limit" | "skipped_plan" | "failed";
  agent: string | null;
  detail: string;
}

export type Scheduled = Automation & { next_run_at: number | null; last_run: AutomationRun | null };

export interface Agent {
  auto_fix: boolean;
  automation: string | null;
  issue: IssueRef | null;
  pr_sent: string[];
  setup: "running" | "failed" | null;
  id: string;
  kind: AgentKind;
  bot: string | null;
  project: string;
  cwd: string;
  branch: string | null;
  worktree: string | null;
  state: AgentState;
  title: string;
  last_message: string;
  /** How much of the model's context window the conversation fills; Claude only. */
  context_percent?: number | null;
  state_since: number;
  subagents: number;
  added: number;
  removed: number;
  waiting_on: string | null;
  exit_code: number | null;
  created_at: number;
  base_branch: string | null;
  question: Question | null;
  session_id: string | null;
  model: string | null;
  effort: string | null;
  transcript_path: string | null;
  total: Sum;
  saving: boolean;
  /** Shared by the agents competing on the same task. */
  race: string | null;
  /** The coordinator that started this worker. */
  parent: string | null;
  coordinator: boolean;
  report: { outcome: "succeeded" | "failed"; summary: string; at: number } | null;
}

export interface Tokens {
  input: number;
  output: number;
  cache_read: number;
  cache_write: number;
  cache_write_1h: number;
}

/** A shell opened on a project. It is not an agent. */
export interface ProjectTerminal {
  id: string;
  project: string;
  name: string;
}

/** Tokens added up and priced. The amount is an estimate from list prices. */
export interface Sum {
  tokens: Tokens;
  usd: number;
  unpriced: boolean;
}

export interface SpendReport {
  total: Sum;
  projects: (Sum & { name: string })[];
  bots: (Sum & { name: string })[];
  /** By UTC day (`2026-12-14`), oldest first; days with no spend are left out. */
  days: (Sum & { name: string })[];
  tasks: (Sum & { id: string; title: string; who: string; project: string; archived: boolean; saving: boolean; team: Sum | null })[];
}

export interface LimitWindow {
  label: string;
  used_percent: number;
  resets_at: number | null;
}

/** A provider's plan limits, as it last reported them. */
export interface Usage {
  provider: "claude" | "codex";
  windows: LimitWindow[];
  updated_at: number;
}

export interface Price {
  input: number;
  output: number;
  cache_read: number;
  cache_write: number;
}

export type Scope = "user" | "project" | "local" | "bot" | "orpheus";

export interface Doc {
  scope: Scope;
  path: string;
  content: string;
}

export interface AgentInfo {
  memory: Doc[];
  context: { used_tokens: number; window_tokens: number; model: string | null } | null;
  rules: Doc[];
  skills: { scope: Scope; name: string; description: string; path: string }[];
  mcp: { scope: Scope; name: string; transport: string; target: string }[];
  hooks: { scope: Scope; event: string; command: string; orpheus: boolean }[];
  problems: { path: string; error: string }[];
}

export type Archived = Agent & { worktree_exists: boolean };

export interface Question {
  id: string;
  kind: "permission" | "choice";
  text: string;
  detail: string;
  options: string[];
  complete: boolean;
}

export interface Answer {
  question_id: string;
  allow?: boolean;
  choice?: number;
  message?: string;
  /** Hand the request over to the agent's own dialog. */
  release?: boolean;
}

export type ChatEntry =
  | { type: "user" | "agent"; id: string; text: string }
  | { type: "tool"; id: string; name: string; summary: string; file: string | null }
  | { type: "result"; id: string; ok: boolean; output: string; note: string | null; added: number; removed: number }
  | { type: "subagent"; id: string; description: string };

export interface ChatCursor {
  file: string;
  offset: number;
}

export interface ChatSubagent {
  /** Of the entry that started it. */
  id: string;
  /** What its conversation is asked for with. */
  agent: string;
  finished: boolean;
  tools: number;
  seconds: number;
}

export interface Chat {
  cursor: ChatCursor | null;
  /** What was read before belongs to another file. */
  reset: boolean;
  entries: ChatEntry[];
  subagents: ChatSubagent[];
}

export type MergeMethod = "merge" | "squash" | "rebase";

export interface MergePlan {
  branch: string;
  base: string;
  pr: number | null;
  pr_url: string | null;
  head: string;
  commits: number;
  blocker: "dirty" | "unpushed" | "not_on_base" | "base_dirty" | "empty" | null;
}

export interface BotSpec {
  name: string;
  role: string;
  agent: "claude" | "codex";
  model: string | null;
  effort: string | null;
  avatar: string | null;
}

export interface Message {
  id: number;
  thread: string;
  from_agent: string;
  from_name: string;
  to_agent: string;
  to_name: string;
  kind: "question" | "reply" | "handoff" | "note" | "worker_done" | "escalation";
  subject: string;
  body: string;
  created_at: number;
}

export interface Bot {
  name: string;
  agent: AgentKind;
  avatar: string | null;
  model: string | null;
  effort: string | null;
  role: string;
  dir: string;
  soul: string;
  memory: string;
}

export interface FileStat {
  path: string;
  added: number;
  removed: number;
  untracked: boolean;
}

export interface CreateAgent {
  project: string;
  kind?: AgentKind;
  bot?: string;
  model?: string;
  effort?: string;
  prompt: string;
  worktree: boolean;
  branch?: string;
  base_branch?: string;
  saving?: boolean;
  coordinator?: boolean;
  issue?: IssueRef;
  auto_fix?: boolean;
}

export interface Runner {
  kind?: AgentKind;
  bot?: string;
  model?: string;
  effort?: string;
}

export interface RaceRequest {
  issue?: IssueRef;
  project: string;
  prompt: string;
  base_branch?: string;
  saving?: boolean;
  runners: Runner[];
}

export interface AgentDefaults {
  model: string | null;
  effort: string | null;
}

export interface Settings {
  language?: "auto" | "en" | "pt-BR";
  workers: { waiting_minutes: number; quiet_minutes: number; claude: AgentDefaults; codex: AgentDefaults };
  auto_fix: { enabled: boolean; minutes: number };
  default_agent: AgentKind;
  claude: AgentDefaults;
  codex: AgentDefaults;
  notifications: { needs_you: boolean; done: boolean };
  shortcuts: Record<string, string>;
  worktrees_dir: string | null;
  editor: { open_command: string | null; server_path: string | null };
  cheap_explore: boolean;
  /** The name Orpheus shows for a project, by its path. */
  project_names: Record<string, string>;
  prices: Record<string, Price>;
  saving: Saving;
}

/** An editor of the user's that was found on this computer. */
export interface FoundEditor {
  id: string;
  label: string;
  command: string;
}

export interface EditorStatus {
  installed: boolean;
  /** The server is the one chosen in the settings. */
  custom: boolean;
  version: string;
  supported: boolean;
  /** Bytes to download. */
  size: number;
  installing: boolean;
  /** Tasks with a server running. */
  running: string[];
}

export interface EditorProgress {
  phase: "download" | "verify" | "extract";
  done: number;
  total: number;
}

export interface Saving {
  enabled: boolean;
  claude: AgentDefaults;
  codex: AgentDefaults;
  max_thread_messages: number;
  max_live_agents: number;
  brief: boolean;
}

export type HubEvent =
  | { type: "settings"; settings: Settings }
  | { type: "agent"; agent: Agent }
  | { type: "removed"; id: string }
  | { type: "message"; message: Message }
  | { type: "usage"; usage: Usage[] }
  | { type: "terminal_opened"; terminal: ProjectTerminal }
  | { type: "terminal_closed"; id: string };

/** Calls a method of the daemon. */
const rpc = <T>(method: string, params: Record<string, unknown> = {}) => invoke<T>("rpc", { method, params });

export const api = {
  projects: () => rpc<string[]>("list_projects"),
  addProject: (path: string) => rpc<string>("add_project", { path }),
  removeProject: (path: string) => rpc<void>("remove_project", { path }),
  checkTools: () => rpc<Tool[]>("check_tools"),
  branches: (project: string) => rpc<Branches>("list_branches", { project }),
  models: (agent: AgentKind, refresh: boolean) => rpc<Catalog>("list_models", { agent, refresh }),
  agents: () => rpc<Agent[]>("list_agents"),
  terminals: () => rpc<ProjectTerminal[]>("list_terminals"),
  openTerminal: (project: string) => rpc<ProjectTerminal>("open_terminal", { project }),
  closeTerminal: (id: string) => rpc<void>("close_terminal", { id }),
  projectSetup: (project: string) => rpc<ProjectSetup>("project_setup", { project }),
  trustProject: (project: string, commands: Commands) => rpc<void>("trust_project", { project, commands }),
  createAgent: (request: CreateAgent) => rpc<Agent>("create_agent", { request }),
  createRace: (request: RaceRequest) => rpc<Agent[]>("create_race", { request }),
  /** Keeps this runner and discards the others of its race. */
  pickRace: (id: string) => rpc<void>("pick_race", { id }),
  kill: (id: string) => rpc<void>("kill_agent", { id }),
  archive: (id: string, removeWorktree: boolean, force = false) =>
    rpc<void>("archive_agent", { id, remove_worktree: removeWorktree, force }),
  settings: () => rpc<Settings>("get_settings"),
  saveSettings: (settings: Settings) => rpc<Settings>("save_settings", { settings }),
  resume: (id: string) => rpc<Agent>("resume_agent", { id }),
  archived: () => rpc<Archived[]>("list_archived"),
  unarchive: (id: string) => rpc<void>("unarchive_agent", { id }),
  uncommitted: (id: string) => rpc<string[]>("uncommitted", { id }),
  answer: (id: string, answer: Answer) => rpc<void>("answer", { id, answer }),
  instruct: (id: string, message: string) => rpc<void>("instruct", { id, message }),
  pause: (id: string) => rpc<void>("pause", { id }),
  chat: (id: string, after: ChatCursor | null, subagent: string | null) => rpc<Chat>("chat", { id, after, subagent }),
  automations: () => rpc<Scheduled[]>("list_automations"),
  automationRuns: (id: string) => rpc<AutomationRun[]>("automation_runs", { id }),
  saveAutomation: (automation: Automation) => rpc<Automation>("save_automation", { automation }),
  deleteAutomation: (id: string) => rpc<void>("delete_automation", { id }),
  runAutomation: (id: string) => rpc<AutomationRun>("run_automation", { id }),
  issues: (project: string, search: string) => rpc<Issue[]>("list_issues", { project, search }),
  setAutoFix: (id: string, on: boolean) => rpc<void>("set_auto_fix", { id, on }),
  prStatus: (id: string) => rpc<PrStatus | null>("pr_status", { id }),
  sendPrFeedback: (id: string, keys: string[]) => rpc<void>("send_pr_feedback", { id, keys }),
  mergePlan: (id: string) => rpc<MergePlan>("merge_plan", { id }),
  merge: (id: string, pr: number | null, head: string, method: MergeMethod) =>
    rpc<void>("merge", { id, pr, head, method }),
  prDraft: (id: string) => rpc<{ body: string; base: string }>("pr_draft", { id }),
  createPr: (id: string, title: string, body: string, draft: boolean) =>
    rpc<string>("create_pr", { id, title, body, draft }),
  saveAttachment: (bytes: Uint8Array, extension: string) =>
    invoke<string>("save_attachment", { bytes: Array.from(bytes), extension }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  detectEditors: () => invoke<FoundEditor[]>("detect_editors"),
  /** In the editor of the settings, or the one given (one of those found). */
  openInEditor: (agent: string, command?: string) => invoke<void>("open_in_editor", { agent, command: command ?? null }),
  editorStatus: () => invoke<EditorStatus>("editor_status"),
  editorInstall: () => invoke<void>("editor_install"),
  editorUninstall: () => invoke<void>("editor_uninstall"),
  /** The address of the web editor for a task, started if needed. */
  editorStart: (agent: string) => invoke<string>("editor_start", { agent }),
  editorStop: (agent: string) => invoke<void>("editor_stop", { agent }),
  onEditorProgress: (handler: (progress: EditorProgress) => void) =>
    listen<EditorProgress>("editor://progress", (e) => handler(e.payload)),
  saveBot: (spec: BotSpec, create: boolean) => rpc<void>("save_bot", { spec, create }),
  saveBotDoc: (name: string, file: "SOUL.md" | "MEMORY.md", content: string) =>
    rpc<void>("save_bot_doc", { name, file, content }),
  removeBot: (name: string) => rpc<void>("remove_bot", { name }),
  onTrayOpen: (handler: (id: string) => void) =>
    listen<string>("tray://open", (e) => handler(e.payload)),
  markSeen: (id: string) => rpc<void>("mark_seen", { id }),
  /** Resolves to the handle to detach with. */
  attach: (id: string, onData: (data: Uint8Array) => void) => {
    const output = new Channel<ArrayBuffer | number[]>();
    output.onmessage = (data) => onData(new Uint8Array(data));
    return invoke<number>("pty_attach", { id, output });
  },
  detach: (terminal: number) => invoke<void>("pty_detach", { terminal }),
  input: (id: string, data: string) => invoke<void>("pty_input", { id, data }),
  resize: (id: string, cols: number, rows: number) => rpc<void>("pty_resize", { id, cols, rows }),
  diffStats: (id: string) => rpc<FileStat[]>("diff_stats", { id }),
  diffPatch: (id: string) => rpc<string>("diff_patch", { id }),
  /** `since` is a UTC hour, as `2026-12-14T03`. */
  spendReport: (since: string | null, saving: boolean | null) => rpc<SpendReport>("spend_report", { since, saving }),
  usage: () => rpc<Usage[]>("usage"),
  priceTable: () => rpc<Record<string, Price>>("price_table"),
  aiInfo: (id: string) => rpc<AgentInfo>("ai_info", { id }),
  bots: () => rpc<Bot[]>("list_bots"),
  messages: () => rpc<Message[]>("list_messages"),
  onEvent: (handler: (event: HubEvent) => void) =>
    listen<HubEvent>("hub://event", (e) => handler(e.payload)),
  /** The daemon was restarted: everything has to be loaded again. */
  onReset: (handler: () => void) => listen("hub://reset", () => handler()),
  daemonOutdated: () => invoke<boolean>("daemon_outdated"),
  /** Windows only: Git Bash is where project commands and shell agents run. */
  gitBashMissing: () => invoke<boolean>("git_bash_missing"),
  /** The version downloaded and waiting for a restart, if any. */
  updateReady: () => invoke<string | null>("update_ready"),
  installUpdate: () => invoke<void>("install_update"),
  onUpdateReady: (handler: (version: string) => void) => listen<string>("update://ready", (e) => handler(e.payload)),
};
