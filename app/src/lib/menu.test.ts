import { describe, expect, it } from "vitest";
import { placeMenu, tidy } from "./menu";

describe("placeMenu", () => {
  it("opens where it was asked for when it fits", () => {
    expect(placeMenu(100, 120, 200, 150, 1000, 800)).toEqual({ left: 100, top: 120 });
  });

  it("moves in from the right and bottom edges", () => {
    expect(placeMenu(950, 780, 200, 150, 1000, 800)).toEqual({ left: 792, top: 642 });
  });

  it("never goes past the top left", () => {
    expect(placeMenu(-20, -5, 200, 150, 1000, 800)).toEqual({ left: 8, top: 8 });
  });
});

describe("tidy", () => {
  const item = (label: string) => ({ label, run: () => {} });
  it("drops rules at the ends and doubled ones", () => {
    const out = tidy([{ separator: true }, item("a"), { separator: true }, { separator: true }, item("b"), { separator: true }]);
    expect(out).toHaveLength(3);
    expect("separator" in out[1]).toBe(true);
  });

  it("leaves an empty menu empty", () => {
    expect(tidy([{ separator: true }])).toEqual([]);
  });
});
