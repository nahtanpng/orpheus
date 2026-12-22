// Board rules without React, so they can be tested.
import { locale, t } from "../i18n";
import type { Agent, AgentKind, AgentState, HubEvent, LimitWindow, Message, ProjectTerminal, Sum, Tokens, Usage } from "../lib/ipc";

export type ColumnId = "turn" | "working" | "done" | "idle";

export const COLUMNS: ColumnId[] = ["turn", "working", "done", "idle"];

export function columnOf(state: AgentState): ColumnId {
  switch (state) {
    case "needs_you":
      return "turn";
    case "starting":
    case "working":
      return "working";
    case "done":
      return "done";
    default:
      return "idle";
  }
}

export function groupByColumn(agents: Agent[]): Record<ColumnId, Agent[]> {
  const out: Record<ColumnId, Agent[]> = { turn: [], working: [], done: [], idle: [] };
  for (const a of agents) out[columnOf(a.state)].push(a);
  for (const [column, list] of Object.entries(out)) {
    // The longest waiting comes first; in the other columns, the most recent.
    list.sort((a, b) => (column === "turn" ? a.state_since - b.state_since : b.state_since - a.state_since));
  }
  return out;
}

/** Order in which a runner holds back its race. */
const BEHIND: ColumnId[] = ["turn", "working", "done", "idle"];

export const runnersOf = (agents: Agent[], race: string) =>
  agents.filter((a) => a.race === race).sort((a, b) => (a.branch ?? "").localeCompare(b.branch ?? ""));

/** The coordinator at the top of a worker's chain, as far as the list holds it. */
function rootOf(agent: Agent, byId: Map<string, Agent>): Agent {
  let a = agent;
  while (a.parent && byId.has(a.parent)) a = byId.get(a.parent)!;
  return a;
}

/** Each agent followed by the workers it started, with their depth. */
export function nested(agents: Agent[]): { agent: Agent; depth: number }[] {
  const ids = new Set(agents.map((a) => a.id));
  const under = (parent: string | null, depth: number): { agent: Agent; depth: number }[] =>
    agents
      .filter((a) => (a.parent && ids.has(a.parent) ? a.parent : null) === parent)
      .sort((a, b) => (depth ? a.created_at - b.created_at : 0))
      .flatMap((agent) => [{ agent, depth }, ...under(agent.id, depth + 1)]);
  return under(null, 0);
}

/**
 * The board's cards. The runners of a race share one, in the column of the one
 * furthest behind. A coordinator and its workers share one too: in the
 * coordinator's column, unless one of them needs you.
 */
export function cardsByColumn(agents: Agent[]): Record<ColumnId, Agent[][]> {
  const byId = new Map(agents.map((a) => [a.id, a]));
  const groups = new Map<string, Agent[]>();
  for (const a of agents) {
    const key = a.race ?? rootOf(a, byId).id;
    groups.set(key, [...(groups.get(key) ?? []), a]);
  }
  const out: Record<ColumnId, Agent[][]> = { turn: [], working: [], done: [], idle: [] };
  for (const [key, group] of groups) {
    const root = byId.get(key);
    const has = (c: ColumnId) => group.some((a) => columnOf(a.state) === c);
    const column = !root ? BEHIND.find(has)! : has("turn") ? "turn" : columnOf(root.state);
    out[column].push(
      !root ? runnersOf(group, key) : [root, ...group.filter((a) => a !== root).sort((a, b) => a.created_at - b.created_at)],
    );
  }
  for (const column of BEHIND) {
    const since = (group: Agent[]) => {
      const times = group.filter((a) => columnOf(a.state) === column).map((a) => a.state_since);
      return column === "turn" ? Math.min(...times) : Math.max(...times);
    };
    out[column].sort((a, b) => (column === "turn" ? since(a) - since(b) : since(b) - since(a)));
  }
  return out;
}

export function longestWaiting(agents: Agent[]): Agent | undefined {
  return groupByColumn(agents).turn[0];
}

/** A project's sessions, newest first. The order ignores state so rows don't jump around. */
export function sessionsOf(agents: Agent[], project: string): Agent[] {
  return agents.filter((a) => a.project === project).sort((a, b) => b.created_at - a.created_at);
}

/** A project's terminals, by number. */
export function terminalsOf(terminals: ProjectTerminal[], project: string): ProjectTerminal[] {
  return terminals.filter((t) => t.project === project).sort((a, b) => a.name.localeCompare(b.name, "en", { numeric: true }));
}

/** Whether an exited agent can be started again. */
/** From here every turn re-reads a lot, and compacting pays off. */
export const FULL_CONTEXT = 70;

export const contextIsFull = (a: Agent) => (a.context_percent ?? 0) >= FULL_CONTEXT;

export const canResume = (a: Agent) => a.state === "exited" && (a.kind === "shell" || !!a.session_id);

export const KINDS: [AgentKind, string][] = [["claude", "Claude Code"], ["codex", "Codex"], ["opencode", "OpenCode"], ["shell", "Terminal"]];

export const EFFORTS = { claude: ["low", "medium", "high", "xhigh", "max"], codex: ["low", "medium", "high", "xhigh"] };

export function search(agents: Agent[], query: string): Agent[] {
  const q = query.trim().toLowerCase();
  const rank = (a: Agent) => (a.state === "needs_you" ? 0 : 1);
  return agents
    .filter((a) =>
      `${a.title} ${a.bot ?? a.kind} ${baseName(a.project)} ${a.branch ?? ""}`.toLowerCase().includes(q),
    )
    .sort((a, b) => rank(a) - rank(b));
}

export function elapsed(since: number, now: number): string {
  const m = Math.floor(Math.max(0, now - since) / 60_000);
  if (m < 1) return t().time.now;
  if (m < 60) return `${m}min`;
  if (m < 1440) return `${Math.floor(m / 60)}h`;
  return `${Math.floor(m / 1440)}d`;
}

export const money = (usd: number) => (usd > 0 && usd < 0.01 ? "<$0.01" : `$${usd.toFixed(2)}`);

/** The estimate of a sum, saying when a model without a price was left out. */
export const estimate = (s: Sum) => (!s.unpriced ? money(s.usd) : s.usd > 0 ? `${money(s.usd)} + ${t().spending.unpriced}` : t().spending.noPrice);

export const totalTokens = (t: Tokens) => t.input + t.output + t.cache_read + t.cache_write + t.cache_write_1h;

export const compact = (n: number) => new Intl.NumberFormat(locale(), { notation: "compact", maximumFractionDigits: 1 }).format(n);

export const breakdown = (tokens: Tokens) =>
  [
    `${t().spending.input} ${compact(tokens.input)}`,
    `${t().spending.output} ${compact(tokens.output)}`,
    `${t().spending.cacheRead} ${compact(tokens.cache_read)}`,
    `${t().spending.cacheWrite} ${compact(tokens.cache_write + tokens.cache_write_1h)}`,
  ].join(" · ");

/** Share of a plan limit from which it is pointed out. */
export const NEAR_LIMIT = 80;

/** How a window stands: once its reset passes, the number read before is void. */
export function limitState(w: LimitWindow, now: number): "reset" | "reached" | "near" | "ok" {
  if (w.resets_at !== null && w.resets_at <= now) return "reset";
  return w.used_percent >= 100 ? "reached" : w.used_percent >= NEAR_LIMIT ? "near" : "ok";
}

/** The same figure as `PAUSE_AT` in usage.rs: from here scheduled runs wait for the reset. */
export const PAUSE_AT = 95;

/** The window of `kind`'s plan that is almost used up and has not reset yet, the one that resets last. */
export function nearlyOut(usage: Usage[], kind: AgentKind, now: number): (LimitWindow & { resets_at: number }) | undefined {
  const windows = usage.find((u) => u.provider === kind)?.windows ?? [];
  return windows
    .filter((w): w is LimitWindow & { resets_at: number } => w.used_percent >= PAUSE_AT && w.resets_at !== null && w.resets_at > now)
    .sort((a, b) => b.resets_at - a.resets_at)[0];
}

export const PROVIDERS: Record<Usage["provider"], string> = { claude: "Claude", codex: "Codex" };

/**
 * The windows to warn about, the worst first: full ones before near ones, then
 * the full one that resets last, or the near one with the most used.
 */
export function limitWarnings(usage: Usage[], now: number) {
  const found = usage.flatMap(({ provider, windows }) =>
    windows.flatMap((window) => {
      const state = limitState(window, now);
      return state === "near" || state === "reached" ? [{ provider, window, state }] : [];
    }),
  );
  // An unknown reset may be the furthest one.
  const until = (w: LimitWindow) => w.resets_at ?? Number.MAX_SAFE_INTEGER;
  return found.sort((a, b) => {
    if (a.state !== b.state) return a.state === "reached" ? -1 : 1;
    return a.state === "reached" ? until(b.window) - until(a.window) : b.window.used_percent - a.window.used_percent;
  });
}

/** `14:00` today, with the weekday on another day. */
export function clock(at: number, now: number): string {
  const date = new Date(at);
  const today = date.toDateString() === new Date(now).toDateString();
  return date.toLocaleString(locale(), { weekday: today ? undefined : "short", hour: "2-digit", minute: "2-digit", hourCycle: "h23" });
}

/**
 * What a card says when the agent's plan has nothing left. A finished turn was
 * not stopped by the limit, and a terminal has no plan.
 */
export function limitNote(agent: Agent, usage: Usage[], now: number): string | null {
  // OpenCode and the terminal have no plan limits to report.
  if (agent.kind === "shell" || agent.kind === "opencode" || agent.state === "done") return null;
  const windows = usage.find((u) => u.provider === agent.kind)?.windows ?? [];
  const reached = windows.filter((w) => limitState(w, now) === "reached");
  if (!reached.length) return null;
  const name = PROVIDERS[agent.kind];
  // Every window that is full has to reset.
  const at = reached.every((w) => w.resets_at !== null) ? Math.max(...reached.map((w) => w.resets_at!)) : null;
  return `${t().limits.reached(name)}${at === null ? "" : ` · ${t().limits.resets(clock(at, now))}`}`;
}

export type Period = "today" | "7d" | "30d" | "all";

/** First UTC hour of a period that starts at local midnight. */
export function periodStart(period: Period, now: Date): string | null {
  if (period === "all") return null;
  const back = { today: 0, "7d": 6, "30d": 29 }[period];
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() - back).toISOString().slice(0, 13);
}

/** The last part of a path, written with `/` or with `\\` as on Windows. */
export const baseName = (path: string) => path.split(/[\\/]/).filter(Boolean).pop() ?? path;

/** What Orpheus calls a project: the name the person gave it, or else its folder's. */
export const projectName = (path: string, names: Record<string, string> | undefined) => names?.[path]?.trim() || baseName(path);

/** The same slug the core uses to name the branch. */
export function slugify(title: string): string {
  return (
    title
      .toLowerCase()
      .normalize("NFD")
      .replace(/[̀-ͯ]/g, "")
      .replace(/[^a-z0-9]+/g, "-")
      .slice(0, 40)
      .replace(/^-+|-+$/g, "") || "task"
  );
}

export interface DiffLine {
  kind: "add" | "del" | "hunk" | "context";
  old: string;
  new: string;
  text: string;
}

/** Splits the patch per file, numbering the lines on both sides. */
export function parsePatch(patch: string): Map<string, DiffLine[]> {
  const files = new Map<string, DiffLine[]>();
  let lines: DiffLine[] = [];
  let oldNo = 0;
  let newNo = 0;
  let inHunk = false;
  for (const text of patch.split("\n")) {
    const file = /^diff --git a\/.* b\/(.*)$/.exec(text);
    if (file) {
      lines = [];
      files.set(file[1], lines);
      inHunk = false;
      continue;
    }
    const hunk = /^@@ -(\d+)(?:,\d+)? \+(\d+)/.exec(text);
    if (hunk) {
      [oldNo, newNo, inHunk] = [Number(hunk[1]), Number(hunk[2]), true];
      lines.push({ kind: "hunk", old: "", new: "", text });
    } else if (text.startsWith("new file (")) {
      // File not tracked by git yet: the core sends the content without a hunk header.
      [newNo, inHunk] = [1, true];
    } else if (!inHunk || text === "") {
      continue;
    } else if (text.startsWith("+")) {
      lines.push({ kind: "add", old: "", new: String(newNo++), text });
    } else if (text.startsWith("-")) {
      lines.push({ kind: "del", old: String(oldNo++), new: "", text });
    } else if (text.startsWith(" ")) {
      lines.push({ kind: "context", old: String(oldNo++), new: String(newNo++), text });
    }
  }
  return files;
}

/** A note on one line of the diff, to send back to the agent. */
export interface Comment {
  path: string;
  /** Line number in the new file, or in the old one for a removed line. */
  line: number;
  removed: boolean;
  /** The line as the diff shows it, with its `+` or `-`. */
  code: string;
  text: string;
}

export const sameLine = (a: Comment, b: Omit<Comment, "text" | "code">) =>
  a.path === b.path && a.line === b.line && a.removed === b.removed;

/** The message pasted into the agent's terminal. */
export function formatReview(comments: Comment[]): string {
  const sorted = [...comments].sort((a, b) => a.path.localeCompare(b.path) || a.line - b.line);
  const notes = sorted.map(
    (c) => `${c.path}:${c.line}${c.removed ? " (removed line)" : ""}\n> ${c.code}\n${c.text.trim()}`,
  );
  return `Review comments on your changes. Please address each one.\n\n${notes.join("\n\n")}`;
}

export interface Data {
  agents: Record<string, Agent>;
  messages: Message[];
  usage: Usage[];
  terminals: ProjectTerminal[];
}

export function reduce(data: Data, event: HubEvent): Data {
  switch (event.type) {
    case "agent":
      return { ...data, agents: { ...data.agents, [event.agent.id]: event.agent } };
    case "removed": {
      const agents = { ...data.agents };
      delete agents[event.id];
      return { ...data, agents };
    }
    case "settings":
      return data;
    case "usage":
      return { ...data, usage: event.usage };
    case "terminal_opened":
      return { ...data, terminals: [...data.terminals.filter((t) => t.id !== event.terminal.id), event.terminal] };
    case "terminal_closed":
      return { ...data, terminals: data.terminals.filter((t) => t.id !== event.id) };
    case "message":
      return data.messages.some((m) => m.id === event.message.id)
        ? data
        : { ...data, messages: [...data.messages, event.message] };
  }
}

/** The text with the paths written at `at`, quoted when they hold spaces. */
export function insertPaths(text: string, at: number, paths: string[]): string {
  // A backslash is the separator of a Windows path, not an escape.
  const windows = (p: string) => /^[A-Za-z]:[\\/]|^\\\\/.test(p);
  const quoted = paths
    .map((p) => (/[\s"']/.test(p) ? `"${p.replace(windows(p) ? /"/g : /["\\]/g, "\\$&")}"` : p))
    .join(" ");
  const before = text.slice(0, at);
  const after = text.slice(at);
  const lead = before && !/\s$/.test(before) ? " " : "";
  const trail = /^\s/.test(after) ? "" : " ";
  return before + lead + quoted + trail + after;
}

export type Schedule = { every: "hourly" | "daily" | "weekdays" | "weekly" | "cron"; time: string; day: string; cron: string };

export function parseSchedule(text: string): Schedule {
  const [every, ...rest] = text.split(" ");
  const base: Schedule = { every: every as Schedule["every"], time: "09:00", day: "mon", cron: "0 9 * * *" };
  if (every === "daily" || every === "weekdays") return { ...base, time: rest[0] };
  if (every === "weekly") return { ...base, day: rest[0], time: rest[1] };
  if (every === "cron") return { ...base, cron: rest.join(" ") };
  return base;
}

/** The text the daemon reads. */
export function scheduleText({ every, time, day, cron }: Schedule): string {
  if (every === "daily" || every === "weekdays") return `${every} ${time}`;
  if (every === "weekly") return `weekly ${day} ${time}`;
  if (every === "cron") return `cron ${cron.trim()}`;
  return every;
}

export function describeSchedule(text: string): string {
  const { every, time, day, cron } = parseSchedule(text);
  const say = t().schedule;
  if (every === "hourly") return say.hourly;
  if (every === "daily") return say.daily(time);
  if (every === "weekdays") return say.weekdays(time);
  if (every === "weekly") return say.weekly(say.days[day] ?? day, time);
  return `cron ${cron}`;
}

/** Part of a total, from 0 to 1; nothing when there is no total. */
export const share = (part: number, total: number) => (total > 0 ? Math.min(1, Math.max(0, part / total)) : 0);

/** The most days the chart draws, so a long history stays readable. */
export const MAX_DAYS = 90;

const DAY = 86_400_000;
const dayOf = (ms: number) => new Date(ms).toISOString().slice(0, 10);

/**
 * A bar for every UTC day of the period, with 0 where nothing was spent, so a quiet
 * day shows as a gap. "Today" has nothing to compare, and without a period (all) it
 * runs from the first day with spend.
 */
export function fillDays(days: { name: string; usd: number }[], period: Period, now: Date): { day: string; usd: number }[] {
  if (period === "today") return [];
  const by = new Map(days.map((d) => [d.name, d.usd]));
  const last = Date.parse(`${dayOf(now.getTime())}T00:00:00Z`);
  const length = period === "7d" ? 7 : period === "30d" ? 30 : days.length ? Math.round((last - Date.parse(`${days[0].name}T00:00:00Z`)) / DAY) + 1 : 0;
  const count = Math.min(Math.max(length, 0), MAX_DAYS);
  return Array.from({ length: count }, (_, i) => {
    const day = dayOf(last - (count - 1 - i) * DAY);
    return { day, usd: by.get(day) ?? 0 };
  });
}
