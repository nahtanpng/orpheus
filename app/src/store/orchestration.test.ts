import { describe, expect, it } from "vitest";
import type { Agent, Message } from "../lib/ipc";
import {
  agentLeft, agentsIn, type Branch, CARD, DEFAULT_WIDTH, fit, layout, MAX_SCALE, MIN_SCALE, orchestrations,
  parsePositions, parseWidth, prune, reveal, starterOf, wheelFactor, zoomAt,
} from "./orchestration";

const agent = (id: string, created_at: number, more: Partial<Agent> = {}) =>
  ({ id, created_at, parent: null, coordinator: false, race: null, project: "/p", state: "idle", ...more }) as Agent;
const message = (from_agent: string, to_agent: string, created_at: number) =>
  ({ id: created_at, from_agent, to_agent, created_at, kind: "handoff" }) as Message;

/** `a(b c)` for a root with two children. */
const shape = (b: Branch): string => b.agent.id + (b.children.length ? `(${b.children.map(shape).join(" ")})` : "");
const shapes = (agents: Agent[], messages: Message[] = []) => orchestrations(agents, messages).map(shape);

describe("who started whom", () => {
  it("is the coordinator, or else the sender of the message that created the session", () => {
    expect(starterOf(agent("w", 5, { parent: "c" }), [message("x", "w", 4)])).toEqual({ id: "c", kind: "worker" });
    expect(starterOf(agent("dev", 5), [message("planner", "dev", 5)])).toEqual({ id: "planner", kind: "message" });
    expect(starterOf(agent("dev", 5), [])).toBeNull();
  });

  it("ignores a message sent to an agent that already existed", () => {
    expect(starterOf(agent("dev", 5), [message("planner", "dev", 6)])).toBeNull();
    expect(shapes([agent("planner", 1), agent("dev", 5)], [message("planner", "dev", 6)])).toEqual([]);
  });
});

describe("orchestrations", () => {
  it("nests workers and hand-offs at any depth, the oldest child first", () => {
    const agents = [agent("qa", 3), agent("reviewer", 4), agent("dev", 2), agent("planner", 1), agent("w", 5, { parent: "reviewer" })];
    const messages = [message("planner", "dev", 2), message("dev", "reviewer", 4), message("dev", "qa", 3), message("qa", "dev", 9)];
    expect(shapes(agents, messages)).toEqual(["planner(dev(qa reviewer(w)))"]);
    const [tree] = orchestrations(agents, messages);
    expect(tree.link).toBeNull();
    expect(tree.children[0].link).toBe("message");
    expect(agentsIn(tree).map((a) => a.id)).toEqual(["planner", "dev", "qa", "reviewer", "w"]);
  });

  it("shows only linked agents and coordinators, the newest root first whatever its state", () => {
    const agents = [
      agent("alone", 9),
      agent("race", 8, { race: "r" }),
      agent("old", 1, { state: "needs_you" }),
      agent("w", 2, { parent: "old" }),
      agent("coordinator", 5, { coordinator: true }),
    ];
    expect(shapes(agents)).toEqual(["coordinator", "old(w)"]);
  });

  it("makes a root of what an archived agent started", () => {
    expect(shapes([agent("dev", 2, { parent: "gone" }), agent("qa", 3, { parent: "dev" })])).toEqual(["dev(qa)"]);
    expect(shapes([agent("w", 2, { parent: "gone" })])).toEqual([]);
  });

  it("survives a cycle, keeping every agent once", () => {
    const agents = [agent("a", 1, { parent: "b" }), agent("b", 2, { parent: "a" }), agent("c", 3, { parent: "b" }), agent("self", 4, { parent: "self" })];
    expect(shapes(agents)).toEqual(["a(b(c))"]);
  });
});

describe("layout", () => {
  const big = [
    agent("r1", 1), agent("a", 2, { parent: "r1" }), agent("b", 3, { parent: "r1" }), agent("c", 4, { parent: "r1" }),
    agent("a1", 5, { parent: "a" }), agent("a2", 6, { parent: "a" }), agent("c1", 7, { parent: "c" }), agent("c2", 8, { parent: "c" }),
    agent("r2", 9), agent("d", 10, { parent: "r2" }), agent("r3", 11, { coordinator: true }),
  ];

  it("never overlaps two cards", () => {
    const at = Object.values(layout(orchestrations(big, [])).positions);
    expect(at).toHaveLength(big.length);
    for (const [i, p] of at.entries()) {
      for (const q of at.slice(i + 1)) {
        expect(Math.abs(p.x - q.x) >= CARD.w || Math.abs(p.y - q.y) >= CARD.h).toBe(true);
      }
    }
  });

  it("puts children to the right and centres the parent on them", () => {
    const { positions: p, edges } = layout(orchestrations(big, []));
    expect(p.a.x).toBeGreaterThan(p.r1.x + CARD.w);
    expect(p.a.y).toBe((p.a1.y + p.a2.y) / 2);
    expect(p.r1.y).toBe((p.a.y + p.c.y) / 2);
    expect(p.r3.y).toBeLessThan(p.r2.y);
    expect(p.r2.y).toBeLessThan(p.a1.y);
    expect(edges).toContainEqual({ from: "r1", to: "a", kind: "worker" });
  });

  it("does not move what was there when an orchestration starts", () => {
    const before = layout(orchestrations(big, [])).positions;
    const after = layout(orchestrations([...big, agent("new", 20, { coordinator: true })], [])).positions;
    expect(after).toMatchObject(before);
  });

  it("puts a moved card where it was left, and counts it in the bounds", () => {
    const { positions, bounds } = layout(orchestrations(big, []), { b: { x: 5000, y: -4000 }, gone: { x: 0, y: 0 } });
    expect(positions.b).toEqual({ x: 5000, y: -4000 });
    expect(positions.gone).toBeUndefined();
    expect(bounds.y).toBe(-4000);
    expect(bounds.x + bounds.w).toBe(5000 + CARD.w);
  });

  it("is empty without orchestrations", () => {
    expect(layout([])).toEqual({ positions: {}, edges: [], bounds: { x: 0, y: 0, w: 0, h: 0 } });
  });
});

describe("camera", () => {
  it("fits everything in the middle, never above 100%", () => {
    expect(fit(1000, 800, { x: 100, y: 0, w: 260, h: 120 })).toEqual({ scale: 1, x: 270, y: 340 });
    const cam = fit(1000, 800, { x: -50, y: -900, w: 2000, h: 900 });
    expect(cam.scale).toBeCloseTo(0.46);
    expect(-50 * cam.scale + cam.x).toBeCloseTo(40);
  });

  it("shows the top of what does not fit even at the smallest scale", () => {
    const cam = fit(1000, 800, { x: 0, y: -90000, w: 260, h: 90000 });
    expect(cam.scale).toBe(MIN_SCALE);
    expect(-90000 * cam.scale + cam.y).toBeCloseTo(40);
  });

  it("keeps the point under the pointer while it zooms, within limits", () => {
    const cam = { scale: 0.8, x: 30, y: -20 };
    const next = zoomAt(cam, 300, 200, 1.3);
    expect((300 - next.x) / next.scale).toBeCloseTo((300 - cam.x) / cam.scale);
    expect((200 - next.y) / next.scale).toBeCloseTo((200 - cam.y) / cam.scale);
    expect(zoomAt(cam, 0, 0, 100).scale).toBe(MAX_SCALE);
    expect(zoomAt(cam, 0, 0, 0.001).scale).toBe(MIN_SCALE);
    const limit = { scale: MAX_SCALE, x: 5, y: 6 };
    expect(zoomAt(limit, 300, 200, 2)).toEqual(limit);
  });

  it("turns the wheel into a zoom in proportion", () => {
    const by = (deltaY: number, deltaMode = 0, ctrlKey = false) => wheelFactor({ deltaY, deltaMode, ctrlKey });
    expect(by(-100)).toBeGreaterThan(1.1);
    expect(by(100)).toBeLessThan(0.9);
    expect(by(-2)).toBeCloseTo(1, 1);
    expect(by(-3, 1)).toBeCloseTo(by(-99));
  });

  it("moves only as far as the card needs", () => {
    const cam = { scale: 1, x: 0, y: 0 };
    expect(reveal(cam, 1000, 800, { x: 100, y: 100 })).toEqual(cam);
    expect(reveal(cam, 1000, 800, { x: -300, y: 790 })).toEqual({ scale: 1, x: 316, y: -126 });
  });
});

describe("what is remembered", () => {
  it("reads stored places, ignoring what is unusable", () => {
    for (const bad of [null, "nonsense", "null", "[1]", "3"]) expect(parsePositions(bad)).toEqual({});
    expect(parsePositions('{"a":{"x":1,"y":2},"b":{"x":"1","y":2},"c":null,"d":{"x":1}}')).toEqual({ a: { x: 1, y: 2 } });
  });

  it("forgets agents that are gone", () => {
    const moved = { a: { x: 1, y: 2 }, b: { x: 3, y: 4 } };
    expect(prune(moved, { a: {} })).toEqual({ a: { x: 1, y: 2 } });
    expect(prune(moved, { a: {}, b: {} })).toBe(moved);
  });

  it("reads the stored width", () => {
    expect(parseWidth("520")).toBe(520);
    for (const bad of [null, "wide", "10"]) expect(parseWidth(bad)).toBe(DEFAULT_WIDTH);
  });
});

describe("the agent that is left", () => {
  const beside = { name: "orchestration", agent: "a" } as const;
  it("is the one on screen before and not after", () => {
    expect(agentLeft({ name: "agent", id: "a" }, { name: "board" })).toBe("a");
    expect(agentLeft(beside, { name: "orchestration" })).toBe("a");
    expect(agentLeft(beside, { name: "orchestration", agent: "b" })).toBe("a");
  });
  it("is nobody when the same agent opens elsewhere", () => {
    expect(agentLeft(beside, { name: "agent", id: "a" })).toBeUndefined();
    expect(agentLeft({ name: "agent", id: "a" }, { name: "agent", id: "a", tab: "diff" })).toBeUndefined();
    expect(agentLeft({ name: "board" }, beside)).toBeUndefined();
  });
});
