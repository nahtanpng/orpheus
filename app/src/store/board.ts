// Board rules without React, so they can be tested.
import type { Agent, AgentKind, AgentState, HubEvent, Message, Sum, Tokens } from "../lib/ipc";

export type ColumnId = "turn" | "working" | "done" | "idle";

export const COLUMNS: { id: ColumnId; title: string; empty: string }[] = [
  { id: "turn", title: "Your turn", empty: "Nobody is waiting for you." },
  { id: "working", title: "Working", empty: "No agent running." },
  { id: "done", title: "Done", empty: "Nothing to review." },
  { id: "idle", title: "Idle", empty: "Nobody idle." },
];

export const STATE_NAMES: Record<ColumnId, string> = {
  turn: "Your turn",
  working: "Working",
  done: "Done",
  idle: "Idle",
};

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

/** The board's cards. The runners of a race share one, in the column of the one furthest behind. */
export function cardsByColumn(agents: Agent[]): Record<ColumnId, Agent[][]> {
  const groups = new Map<string, Agent[]>();
  for (const a of agents) {
    const key = a.race ?? a.id;
    groups.set(key, [...(groups.get(key) ?? []), a]);
  }
  const out: Record<ColumnId, Agent[][]> = { turn: [], working: [], done: [], idle: [] };
  for (const group of groups.values()) {
    const column = BEHIND.find((c) => group.some((a) => columnOf(a.state) === c))!;
    out[column].push(group.length > 1 ? runnersOf(group, group[0].race!) : group);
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

/** Whether an exited agent can be started again. */
export const canResume = (a: Agent) => a.state === "exited" && (a.kind === "shell" || !!a.session_id);

export const KINDS: [AgentKind, string][] = [["claude", "Claude"], ["codex", "Codex"], ["shell", "Terminal"]];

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
  if (m < 1) return "now";
  if (m < 60) return `${m}min`;
  if (m < 1440) return `${Math.floor(m / 60)}h`;
  return `${Math.floor(m / 1440)}d`;
}

export const money = (usd: number) => (usd > 0 && usd < 0.01 ? "<$0.01" : `$${usd.toFixed(2)}`);

/** The estimate of a sum, saying when a model without a price was left out. */
export const estimate = (s: Sum) => (!s.unpriced ? money(s.usd) : s.usd > 0 ? `${money(s.usd)} + unpriced` : "no price");

export const totalTokens = (t: Tokens) => t.input + t.output + t.cache_read + t.cache_write + t.cache_write_1h;

export const compact = (n: number) => new Intl.NumberFormat("en-US", { notation: "compact", maximumFractionDigits: 1 }).format(n);

export const breakdown = (t: Tokens) =>
  [
    `input ${compact(t.input)}`,
    `output ${compact(t.output)}`,
    `cache read ${compact(t.cache_read)}`,
    `cache write ${compact(t.cache_write + t.cache_write_1h)}`,
  ].join(" · ");

export type Period = "today" | "7d" | "30d" | "all";

/** First UTC hour of a period that starts at local midnight. */
export function periodStart(period: Period, now: Date): string | null {
  if (period === "all") return null;
  const back = { today: 0, "7d": 6, "30d": 29 }[period];
  return new Date(now.getFullYear(), now.getMonth(), now.getDate() - back).toISOString().slice(0, 13);
}

export const baseName = (path: string) => path.split("/").filter(Boolean).pop() ?? path;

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
    case "message":
      return data.messages.some((m) => m.id === event.message.id)
        ? data
        : { ...data, messages: [...data.messages, event.message] };
  }
}
