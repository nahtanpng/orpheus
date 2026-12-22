import { describe, expect, it } from "vitest";
import type { Agent, AgentState, Bot, Message } from "../lib/ipc";
import { activityOf, lastTool, mainAgent, TALK_MS, talkTarget, toolActivity } from "./office";

const agent = (id: string, bot: string | null, state: AgentState, since = 0) =>
  ({ id, bot, state, state_since: since }) as Agent;
const bot = { name: "ada" } as Bot;
const said = (from: string, at: number, to = "") => ({ from_name: from, to_name: to, created_at: at }) as Message;

describe("mainAgent", () => {
  it("ignores agents without a bot and those of other bots", () => {
    expect(mainAgent([agent("a", null, "working"), agent("b", "bob", "working")], "ada")).toBeUndefined();
  });
  it("prefers the most urgent, then the most recent", () => {
    const working = agent("w", "ada", "working", 9);
    expect(mainAgent([working, agent("t", "ada", "needs_you", 1)], "ada")?.id).toBe("t");
    expect(mainAgent([agent("old", "ada", "working", 2), working], "ada")?.id).toBe("w");
    expect(mainAgent([agent("i", "ada", "exited", 99), agent("d", "ada", "done", 1)], "ada")?.id).toBe("d");
  });
});

describe("activityOf", () => {
  it.each([
    ["needs_you", "asking"], ["done", "celebrating"], ["idle", "coffee"], ["exited", "coffee"],
    ["working", "thinking"], ["starting", "thinking"],
  ] as const)("%s is %s", (state, expected) => {
    expect(activityOf(bot, agent("a", "ada", state), undefined, [], 0)).toBe(expected);
  });
  it("has coffee without an agent", () => {
    expect(activityOf(bot, undefined, undefined, [], 0)).toBe("coffee");
  });
  it("talks while working and a message of its own is recent", () => {
    const a = agent("a", "ada", "working");
    const tool = { name: "Bash", summary: "" };
    expect(activityOf(bot, a, tool, [said("bot:ada", 1000)], 1000 + TALK_MS - 1)).toBe("talking");
    expect(activityOf(bot, a, tool, [said("bot:ada", 1000)], 1000 + TALK_MS)).toBe("terminal");
    expect(activityOf(bot, a, tool, [said("bot:bob", 1000)], 1001)).toBe("terminal");
  });
});

describe("tools", () => {
  it.each([
    ["Edit", "typing"], ["Write", "typing"], ["Bash", "terminal"], ["Grep", "reading"],
    ["WebFetch", "web"], ["Agent", "talking"], ["mcp__x__y", "thinking"],
  ])("%s is %s", (name, expected) => {
    expect(toolActivity({ name, summary: "" })).toBe(expected);
  });
  it("takes the last call, subagents included, and keeps the previous one", () => {
    const read = { type: "tool", id: "1", name: "Read", summary: "a.ts", file: null } as const;
    const sub = { type: "subagent", id: "2", description: "look" } as const;
    expect(lastTool([read, sub], undefined)).toEqual({ name: "Agent", summary: "look" });
    expect(lastTool([read, { type: "agent", id: "3", text: "hi" }], undefined)?.name).toBe("Read");
    expect(lastTool([], { name: "Bash", summary: "ls" })?.name).toBe("Bash");
  });
});

describe("talkTarget", () => {
  const bots = ["ada", "bob", "cy"];
  it("is the bot of the latest fresh message", () => {
    expect(talkTarget("ada", bots, [said("bot:ada", 2, "bot:cy"), said("bot:ada", 1, "bot:bob")], 3)).toBe("cy");
  });
  it("is nobody once the message is old, or when it went to a plain agent", () => {
    expect(talkTarget("ada", bots, [said("bot:ada", 1, "bot:bob")], 1 + TALK_MS)).toBeNull();
    expect(talkTarget("ada", bots, [said("bot:ada", 1, "agent 1234abcd")], 2)).toBeNull();
  });
  it("makes a bot talk even after its turn ended, unless it needs you", () => {
    const messages = [said("bot:ada", 1, "bot:bob")];
    expect(activityOf(bot, agent("a", "ada", "done"), undefined, messages, 2, bots)).toBe("talking");
    expect(activityOf(bot, agent("a", "ada", "needs_you"), undefined, messages, 2, bots)).toBe("asking");
  });
});
