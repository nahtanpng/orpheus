// Fake bots to watch the office without running agents. Only reachable in dev builds.
import type { Agent, Bot } from "../lib/ipc";
import type { Activity, Tool } from "../store/office";
import { NAP_MS } from "./sim";

const BOTS = [["ada", "athena"], ["bob", "apollo"], ["cy", "hermes"], ["dee", "hades"], ["eve", "artemis"], ["fay", "aphrodite"], ["gil", "zeus"]];

/** One column per bot; every step each bot moves on to the next activity. */
const CYCLE: Activity[] = [
  "typing", "terminal", "coffee", "reading", "asking", "web", "coffee",
  "talking", "thinking", "coffee", "celebrating", "typing", "coffee", "coffee",
];
export const DEMO_STEP_MS = 25_000;

export function demoStaff(step: number, startedAt: number) {
  return BOTS.map(([name, avatar], i) => {
    // The last one never works, to show the nap.
    const napping = i === BOTS.length - 1;
    const activity = napping ? "coffee" : CYCLE[(step + i * 2) % CYCLE.length];
    return {
      bot: { name, avatar, role: "demo" } as Bot,
      agent: { title: "demo task", state_since: napping ? startedAt - NAP_MS : Date.now() } as Agent,
      tool: undefined as Tool | undefined,
      activity,
      talkTo: activity === "talking" ? BOTS[(i + 3) % BOTS.length][0] : null,
    };
  });
}
