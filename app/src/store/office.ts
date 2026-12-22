// Office rules without React, so they can be tested.
import type { Agent, Bot, ChatEntry, Message } from "../lib/ipc";
import { type ColumnId, columnOf } from "./board";

export type Activity =
  | "typing" | "terminal" | "reading" | "web" | "talking" | "thinking"
  | "asking" | "celebrating" | "coffee";

export interface Tool {
  name: string;
  summary: string;
}

/** How long a bot keeps talking after it sent a message. */
export const TALK_MS = 20_000;

const TOOLS: Record<string, Activity> = {
  Edit: "typing", Write: "typing", MultiEdit: "typing", NotebookEdit: "typing",
  Bash: "terminal",
  Read: "reading", Grep: "reading", Glob: "reading", LS: "reading",
  WebSearch: "web", WebFetch: "web",
  Task: "talking", Agent: "talking",
};

export const toolActivity = (tool: Tool | undefined): Activity =>
  (tool && TOOLS[tool.name]) || "thinking";

/** The last call among what was read of a transcript; `before` if there was none. */
export function lastTool(entries: ChatEntry[], before: Tool | undefined): Tool | undefined {
  for (let i = entries.length - 1; i >= 0; i--) {
    const e = entries[i];
    if (e.type === "tool") return { name: e.name, summary: e.summary };
    if (e.type === "subagent") return { name: "Agent", summary: e.description };
  }
  return before;
}

const PRIORITY: ColumnId[] = ["turn", "working", "done", "idle"];

/** The agent that says what the bot is doing: the most urgent, then the most recent. */
export function mainAgent(agents: Agent[], bot: string): Agent | undefined {
  const rank = (a: Agent) => PRIORITY.indexOf(columnOf(a.state));
  return agents
    .filter((a) => a.bot === bot)
    .sort((a, b) => rank(a) - rank(b) || b.state_since - a.state_since)[0];
}

export function activityOf(bot: Bot, agent: Agent | undefined, tool: Tool | undefined, messages: Message[], now: number, bots: string[] = []): Activity {
  const column = agent && columnOf(agent.state);
  if (column === "turn") return "asking";
  // A message to another bot is worth the walk, even if the turn ended right after it.
  if (talkTarget(bot.name, bots, messages, now)) return "talking";
  switch (column) {
    case "done":
      return "celebrating";
    case "working": {
      const from = `bot:${bot.name}`;
      if (messages.some((m) => m.from_name === from && now - m.created_at < TALK_MS)) return "talking";
      return toolActivity(tool);
    }
    default:
      return "coffee";
  }
}

/** The bot this one messaged last, while the conversation is fresh. */
export function talkTarget(bot: string, bots: string[], messages: Message[], now: number): string | null {
  let last: Message | null = null;
  for (const m of messages)
    if (m.from_name === `bot:${bot}` && now - m.created_at < TALK_MS && (!last || m.created_at > last.created_at)) last = m;
  const to = last?.to_name.replace(/^bot:/, "");
  return last?.to_name.startsWith("bot:") && to && to !== bot && bots.includes(to) ? to : null;
}
