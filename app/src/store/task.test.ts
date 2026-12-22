import { describe, expect, it } from "vitest";
import type { Branches } from "../lib/ipc";
import { baseRows, proposedBranch } from "./task";

const branches: Branches = { all: ["old", "feat/x", "main", "other"], current: "feat/x", default: "main", older: ["old"] };

describe("new task", () => {
  it("names the branch after the first line, the issue or the terminal", () => {
    expect(proposedBranch("Show the reset time\nmore", undefined, false)).toBe("");
    expect(proposedBranch("", undefined, false)).toBe("");
    expect(proposedBranch("#12 No reset time\n\nbody", { number: 12, url: "" }, false)).toBe("issue-12-no-reset-time");
    expect(proposedBranch("ignored", undefined, true)).toBe("terminal");
  });

  it("puts the main branch first and older ones apart", () => {
    const { top, older } = baseRows(branches, "", "main");
    expect(top).toEqual([{ name: "main", note: "default" }, { name: "feat/x", note: "checked out" }, { name: "other", note: "" }]);
    expect(older).toEqual([{ name: "old", note: "" }]);
  });

  it("keeps the picked branch in sight and searches the older ones", () => {
    expect(baseRows(branches, "", "old").top.map((r) => r.name)).toContain("old");
    expect(baseRows(branches, "OL", "main").older.map((r) => r.name)).toEqual(["old"]);
  });
});
