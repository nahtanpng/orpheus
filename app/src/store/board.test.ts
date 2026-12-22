import { describe, expect, it } from "vitest";
import type { Agent, AgentState } from "../lib/ipc";
import { baseName, elapsed, formatReview, groupByColumn, longestWaiting, parsePatch, reduce, search, sessionsOf, slugify, estimate, periodStart, cardsByColumn, nested, insertPaths, terminalsOf, parseSchedule, scheduleText, limitNote, limitState, limitWarnings, contextIsFull, nearlyOut, share, projectName, fillDays } from "./board";

const agent = (id: string, state: AgentState, since: number, title = id) =>
  ({ id, state, state_since: since, title, kind: "claude", bot: null, project: "/p", branch: null }) as Agent;

describe("board", () => {
  it("groups by state: oldest first only in Your turn", () => {
    const cols = groupByColumn([
      agent("newer", "needs_you", 20),
      agent("older", "needs_you", 10),
      agent("stale", "done", 1),
      agent("recent", "done", 9),
      agent("x", "exited", 1),
    ]);
    expect(cols.turn.map((a) => a.id)).toEqual(["older", "newer"]);
    expect(cols.done.map((a) => a.id)).toEqual(["recent", "stale"]);
    expect(cols.idle.map((a) => a.id)).toEqual(["x"]);
  });

  it("finds who has been waiting the longest", () => {
    expect(longestWaiting([agent("a", "done", 1)])).toBeUndefined();
    expect(longestWaiting([agent("a", "needs_you", 5), agent("b", "needs_you", 2)])?.id).toBe("b");
  });

  it("search puts the waiting ones first", () => {
    const all = [agent("a", "done", 1, "fix timezone"), agent("b", "needs_you", 1, "Timezone in the report")];
    expect(search(all, "timezone").map((a) => a.id)).toEqual(["b", "a"]);
    expect(search(all, "nothing")).toEqual([]);
  });

  it("lists a project's sessions newest first, whatever their state", () => {
    const at = (id: string, created_at: number, project = "/p") => ({ ...agent(id, "idle", 1), created_at, project });
    const list = sessionsOf([at("old", 1), at("other", 9, "/q"), { ...at("new", 2), state: "needs_you" }], "/p");
    expect(list.map((a) => a.id)).toEqual(["new", "old"]);
  });

  it("applies hub events", () => {
    let data = reduce({ agents: {}, messages: [], usage: [], terminals: [] }, { type: "agent", agent: agent("a", "idle", 1) });
    expect(Object.keys(data.agents)).toEqual(["a"]);
    data = reduce(data, { type: "removed", id: "a" });
    expect(data.agents).toEqual({});
  });

  it("lists a project's terminals by number", () => {
    const shell = (name: string, project = "/p") => ({ id: `${project} ${name}`, project, name });
    const list = terminalsOf([shell("Terminal 10"), shell("Terminal 2"), shell("Terminal 1", "/q"), shell("Terminal 1")], "/p");
    expect(list.map((t) => t.name)).toEqual(["Terminal 1", "Terminal 2", "Terminal 10"]);
  });

  it("numbers the diff lines per file", () => {
    const files = parsePatch(
      "diff --git a/a.ts b/a.ts\n--- a/a.ts\n+++ b/a.ts\n@@ -3,2 +3,2 @@\n same\n-old\n+new\ndiff --git a/b b/b\nnew file (1 lines)\n+one\n",
    );
    expect(files.get("a.ts")!.map((l) => [l.kind, l.old, l.new])).toEqual([
      ["hunk", "", ""],
      ["context", "3", "3"],
      ["del", "4", ""],
      ["add", "", "4"],
    ]);
    expect(files.get("b")).toEqual([{ kind: "add", old: "", new: "1", text: "+one" }]);
  });

  it("formats the time and the branch", () => {
    expect(elapsed(0, 59_000)).toBe("now");
    expect(elapsed(0, 3_700_000)).toBe("1h");
    expect(slugify("Fix the session!")).toBe("fix-the-session");
  });
});

describe("formatReview", () => {
  it("orders by file and line and quotes each one", () => {
    const text = formatReview([
      { path: "b.ts", line: 2, removed: false, code: "+const b = 1;", text: "rename this " },
      { path: "a.ts", line: 9, removed: true, code: "-check()", text: "keep the check" },
    ]);
    expect(text).toBe(
      "Review comments on your changes. Please address each one.\n\n" +
        "a.ts:9 (removed line)\n> -check()\nkeep the check\n\n" +
        "b.ts:2\n> +const b = 1;\nrename this",
    );
  });
});

describe("spend", () => {
  it("formats estimates and period starts", () => {
    const tokens = { input: 1, output: 0, cache_read: 0, cache_write: 0, cache_write_1h: 0 };
    expect(estimate({ tokens, usd: 0.004, unpriced: false })).toBe("<$0.01");
    expect(estimate({ tokens, usd: 2, unpriced: true })).toBe("$2.00 + unpriced");
    expect(estimate({ tokens, usd: 0, unpriced: true })).toBe("no price");
    const now = new Date(2026, 11, 14, 15);
    expect(periodStart("all", now)).toBeNull();
    expect(periodStart("7d", now)).toBe(new Date(2026, 11, 8).toISOString().slice(0, 13));
  });
});

describe("races", () => {
  it("share a card in the column of the runner furthest behind", () => {
    const runner = (id: string, state: AgentState) => ({ ...agent(id, state, 1), race: "r", branch: id });
    const cards = cardsByColumn([runner("b", "working"), runner("a", "done"), agent("solo", "done", 5)]);
    expect(cards.working.map((g) => g.map((a) => a.id))).toEqual([["a", "b"]]);
    expect(cards.done.map((g) => g.map((a) => a.id))).toEqual([["solo"]]);
    expect(cardsByColumn([runner("a", "done"), runner("b", "exited")]).done).toHaveLength(1);
  });
});

describe("coordinators", () => {
  const worker = (id: string, state: AgentState, parent: string, created = 0) =>
    ({ ...agent(id, state, 1), parent, created_at: created });

  it("share a card in their column, unless a worker needs you", () => {
    const lead = agent("lead", "done", 1);
    const calm = cardsByColumn([worker("w", "working", "lead"), lead]);
    expect(calm.done.map((g) => g.map((a) => a.id))).toEqual([["lead", "w"]]);
    const asking = cardsByColumn([lead, worker("w", "needs_you", "lead"), worker("h", "idle", "w", 1)]);
    expect(asking.turn.map((g) => g.map((a) => a.id))).toEqual([["lead", "w", "h"]]);
    // Without its coordinator a worker is a card like any other.
    expect(cardsByColumn([worker("w", "done", "gone")]).done).toHaveLength(1);
  });

  it("list their workers right under them", () => {
    const list = [worker("b", "idle", "lead", 2), agent("lead", "idle", 1), agent("solo", "idle", 1), worker("a", "idle", "lead", 1)];
    expect(nested(list).map((n) => `${n.depth}:${n.agent.id}`)).toEqual(["0:lead", "1:a", "1:b", "0:solo"]);
  });
});

describe("insertPaths", () => {
  it("writes where the cursor is, quoting what needs it", () => {
    expect(insertPaths("", 0, ["/a.png"])).toBe("/a.png ");
    expect(insertPaths("see now", 3, ["/a.png", "/b c"])).toBe('see /a.png "/b c" now');
    expect(insertPaths("x", 1, ['/q"t'])).toBe('x "/q\\"t" ');
    // Backslashes of a Windows path stay as they are.
    expect(insertPaths("", 0, ["C:\\Users\\a b\\x.png"])).toBe('"C:\\Users\\a b\\x.png" ');
  });
});

describe("baseName", () => {
  it("reads both kinds of separator", () => {
    expect(baseName("/home/me/orpheus")).toBe("orpheus");
    expect(baseName("C:\\Users\\me\\orpheus\\")).toBe("orpheus");
    expect(baseName("C:/Users/me/orpheus")).toBe("orpheus");
  });
});

describe("schedules", () => {
  it("reads back what it writes", () => {
    for (const text of ["hourly", "daily 07:30", "weekdays 09:00", "weekly fri 18:00", "cron */5 * * * *"]) {
      expect(scheduleText(parseSchedule(text))).toBe(text);
    }
  });
});

describe("plan limits", () => {
  const now = new Date(2026, 11, 14, 10).getTime();
  const hour = 3_600_000;
  const window = (used_percent: number, resets_at: number | null) => ({ label: "5-hour", used_percent, resets_at });
  const usage = (...windows: ReturnType<typeof window>[]) => [{ provider: "claude" as const, windows, updated_at: now }];
  const card = (over: Partial<Agent>) => ({ kind: "claude", state: "idle", ...over }) as Agent;

  it("points out a limit from 80% until it resets", () => {
    expect(limitState(window(79.9, now + hour), now)).toBe("ok");
    expect(limitState(window(80, now + hour), now)).toBe("near");
    expect(limitState(window(100, null), now)).toBe("reached");
    expect(limitState(window(100, now), now)).toBe("reset");
  });

  it("tells a stopped card when the last full window resets", () => {
    const full = usage(window(100, now + hour), window(104, now + 3 * hour));
    expect(limitNote(card({}), full, now)).toBe("Claude limit reached · resets 13:00");
    expect(limitNote(card({ state: "working" }), full, now)).not.toBeNull();
    expect(limitNote(card({ state: "done" }), full, now)).toBeNull();
    expect(limitNote(card({ kind: "codex" }), full, now)).toBeNull();
    expect(limitNote(card({}), usage(window(99, now + hour)), now)).toBeNull();
    expect(limitNote(card({}), usage(window(100, null)), now)).toBe("Claude limit reached");
  });

  it("warns about the worst window first", () => {
    const named = (label: string, used_percent: number, resets_at: number | null) => ({ label, used_percent, resets_at });
    const of = (provider: "claude" | "codex", ...windows: ReturnType<typeof named>[]) => ({ provider, windows, updated_at: now });
    const picked = (...all: ReturnType<typeof of>[]) => limitWarnings(all, now).map((w) => `${w.provider} ${w.window.label} ${w.state}`);

    expect(picked(of("claude", named("5-hour", 79, now + hour), named("Weekly", 100, now - 1)))).toEqual([]);
    expect(picked(of("claude", named("5-hour", 81, now + hour)), of("codex", named("Weekly", 95, now + hour)))).toEqual([
      "codex Weekly near",
      "claude 5-hour near",
    ]);
    // A full window comes before a near one, and the last to reset before the rest.
    expect(
      picked(of("claude", named("5-hour", 100, now + hour), named("Weekly", 99, now + hour)), of("codex", named("Weekly", 100, now + 9 * hour))),
    ).toEqual(["codex Weekly reached", "claude 5-hour reached", "claude Weekly near"]);
  });
});

describe("context", () => {
  it("is full from 70% and not before, or when unknown", () => {
    const a = agent("a", "done", 0);
    expect(contextIsFull(a)).toBe(false);
    expect(contextIsFull({ ...a, context_percent: 69 })).toBe(false);
    expect(contextIsFull({ ...a, context_percent: 70 })).toBe(true);
    expect(contextIsFull({ ...a, context_percent: null })).toBe(false);
  });
});

describe("nearlyOut", () => {
  const usage = [{ provider: "claude" as const, updated_at: 1, windows: [
    { label: "5-hour", used_percent: 96, resets_at: 2000 },
    { label: "Weekly", used_percent: 97, resets_at: 9000 },
    { label: "Opus", used_percent: 50, resets_at: 9000 },
  ] }];
  it("is the nearly used window that resets last, and nothing once it has reset", () => {
    expect(nearlyOut(usage, "claude", 1000)?.label).toBe("Weekly");
    expect(nearlyOut(usage, "claude", 5000)?.label).toBe("Weekly");
    expect(nearlyOut(usage, "claude", 9000)).toBeUndefined();
    expect(nearlyOut(usage, "codex", 1000)).toBeUndefined();
  });
});

describe("share", () => {
  it("is the part of the total, kept between 0 and 1", () => {
    expect(share(25, 100)).toBe(0.25);
    expect(share(5, 0)).toBe(0);
    expect(share(150, 100)).toBe(1);
    expect(share(-1, 100)).toBe(0);
  });
});

describe("projectName", () => {
  it("prefers the name the person gave, and falls back to the folder", () => {
    expect(projectName("/work/orpheus", { "/work/orpheus": "Orfeu" })).toBe("Orfeu");
    expect(projectName("/work/orpheus", {})).toBe("orpheus");
    expect(projectName("/work/orpheus", { "/work/orpheus": "  " })).toBe("orpheus");
    expect(projectName("/work/orpheus", undefined)).toBe("orpheus");
  });
});

describe("fillDays", () => {
  const now = new Date("2026-12-20T15:00:00Z");

  it("draws a bar for each day, 0 where nothing was spent", () => {
    const out = fillDays([{ name: "2026-12-18", usd: 2 }, { name: "2026-12-20", usd: 1 }], "7d", now);
    expect(out).toHaveLength(7);
    expect(out[0].day).toBe("2026-12-14");
    expect(out[6]).toEqual({ day: "2026-12-20", usd: 1 });
    expect(out.find((d) => d.day === "2026-12-19")?.usd).toBe(0);
  });

  it("has nothing to draw for today", () => {
    expect(fillDays([{ name: "2026-12-20", usd: 5 }], "today", now)).toEqual([]);
  });

  it("starts at the first day with spend when there is no period", () => {
    const out = fillDays([{ name: "2026-12-17", usd: 3 }], "all", now);
    expect(out.map((d) => d.day)).toEqual(["2026-12-17", "2026-12-18", "2026-12-19", "2026-12-20"]);
    expect(fillDays([], "all", now)).toEqual([]);
  });

  it("keeps only the latest days of a long history", () => {
    const out = fillDays([{ name: "2025-01-01", usd: 1 }], "all", now);
    expect(out).toHaveLength(90);
    expect(out[89].day).toBe("2026-12-20");
  });
});
