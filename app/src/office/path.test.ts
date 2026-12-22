import { describe, expect, it } from "vitest";
import { findPath } from "./path";

const grid = (rows: string[]) => ({
  cols: rows[0].length,
  rows: rows.length,
  walkable: [...rows.join("")].map((c) => c === "."),
});

describe("findPath", () => {
  it("goes around furniture", () => {
    const path = findPath(grid(["...", ".#.", "..."]), { x: 0, y: 1 }, { x: 2, y: 1 });
    expect(path).toHaveLength(4);
    expect(path).not.toContainEqual({ x: 1, y: 1 });
  });
  it("may end on a blocked tile", () => {
    expect(findPath(grid(["..#"]), { x: 0, y: 0 }, { x: 2, y: 0 })).toHaveLength(2);
  });
  it("is null when walled off", () => {
    expect(findPath(grid([".#.", ".#."]), { x: 0, y: 0 }, { x: 2, y: 0 })).toBeNull();
  });
  it("is empty when already there", () => {
    expect(findPath(grid(["."]), { x: 0, y: 0 }, { x: 0, y: 0 })).toEqual([]);
  });
});
