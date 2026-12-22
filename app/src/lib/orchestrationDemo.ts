// Fake orchestrations to see the canvas without running agents. Only reachable in dev builds.
import type { Agent, Message } from "./ipc";

const MINUTE = 60_000;

export function demoOrchestrations(now: number): { agents: Agent[]; messages: Message[] } {
  let age = 90;
  const agent = (id: string, title: string, more: Partial<Agent>): Agent => ({
    id: `demo-${id}`, title, kind: "claude", bot: null, project: "/demo/orpheus", cwd: "/demo/orpheus", branch: "feat/demo", worktree: null,
    state: "idle", state_since: now - (age % 17) * MINUTE, created_at: now - age-- * MINUTE, last_message: "", subagents: 0, added: 0, removed: 0,
    waiting_on: null, exit_code: null, base_branch: "main", question: null, session_id: `demo-${id}`, model: null, effort: null, transcript_path: null,
    total: { tokens: { input: 0, output: 0, cache_read: 0, cache_write: 0, cache_write_1h: 0 }, usd: 0, unpriced: false },
    saving: false, race: null, parent: null, coordinator: false, report: null, auto_fix: false, automation: null, issue: null, pr_sent: [], setup: null,
    ...more,
  });
  const agents = [
    agent("lead", "Move the settings page to the new design", { coordinator: true, state: "working" }),
    agent("w1", "Rewrite the form fields", { parent: "demo-lead", state: "needs_you", question: { id: "q", kind: "permission", text: "Run this command?", detail: "npm test", options: [], complete: true } }),
    agent("w2", "Update the texts in both languages", { parent: "demo-lead", kind: "codex", state: "done", added: 42, removed: 7 }),
    agent("w3", "Check every screen that opens the settings page and list what still uses the old one", { parent: "demo-lead", kind: "opencode", state: "exited", exit_code: 0 }),
    agent("planner", "Plan the orchestration screen", { bot: "Planner", state: "done" }),
    agent("dev", "Implement the plan", { bot: "Dev", state: "working" }),
    agent("qa", "Test the orchestration screen", { bot: "QA", state: "starting" }),
    agent("reviewer", "Review the commits", { bot: "Reviewer", state: "idle" }),
    agent("solo", "Coordinate the release", { coordinator: true, kind: "codex", state: "idle", project: "/demo/site", branch: null }),
  ];
  const opened = (from: string, to: string, kind: Message["kind"]): Message => {
    const target = agents.find((a) => a.id === `demo-${to}`)!;
    return {
      id: target.created_at, thread: to, from_agent: `demo-${from}`, from_name: `bot:${from}`, to_agent: target.id, to_name: `bot:${to}`,
      kind, subject: "", body: "demo", created_at: target.created_at,
    };
  };
  return {
    agents,
    messages: [
      opened("planner", "dev", "handoff"),
      opened("dev", "qa", "question"),
      opened("dev", "reviewer", "handoff"),
      // Sent to an agent that already existed: it links nothing.
      { ...opened("lead", "planner", "note"), id: 1, created_at: now },
    ],
  };
}
