import { describe, expect, it } from "vitest";
import { artSize, type Box, depthSort, toPlan, toScreen } from "./iso";

const size = { cols: 34, rows: 16 };

describe("projection", () => {
  it.each([[0, 0], [16, 32], [200, 40], [520, 250]])("brings (%i, %i) back from the screen", (x, y) => {
    const p = toScreen(size, x, y);
    expect(toPlan(size, p.x, p.y)).toEqual({ x, y });
  });

  it("draws +x down and to the right, +y down and to the left", () => {
    const o = toScreen(size, 100, 100);
    expect(toScreen(size, 116, 100)).toEqual({ x: o.x + 16, y: o.y + 8 });
    expect(toScreen(size, 100, 116)).toEqual({ x: o.x - 16, y: o.y + 8 });
  });

  it("fits every corner of the floor", () => {
    const { w, h } = artSize(size);
    for (const [x, y] of [[0, 0], [size.cols * 16, 0], [0, size.rows * 16], [size.cols * 16, size.rows * 16]]) {
      const p = toScreen(size, x, y);
      expect(p.x >= 0 && p.x <= w && p.y >= 0 && p.y <= h).toBe(true);
    }
  });
});

describe("depthSort", () => {
  const item = (id: string, x0: number, y0: number, x1: number, y1: number) => ({ id, box: { x0, y0, x1, y1 } as Box });
  const order = (...items: ReturnType<typeof item>[]) => depthSort(items).map((i) => i.id);

  it("draws what is further back first", () => {
    expect(order(item("front", 16, 16, 32, 32), item("back", 0, 0, 16, 16))).toEqual(["back", "front"]);
  });

  it("puts a long table behind a bot in front of its far end", () => {
    expect(order(item("bot", 3, 35, 13, 45), item("table", 0, 0, 96, 32))).toEqual(["table", "bot"]);
  });

  it("puts a long table in front of a bot behind its near end", () => {
    expect(order(item("table", 0, 32, 96, 64), item("bot", 83, 19, 93, 29))).toEqual(["bot", "table"]);
  });

  it("keeps every item when boxes overlap", () => {
    expect(order(item("a", 0, 0, 16, 16), item("b", 8, 8, 24, 24), item("c", 4, 4, 20, 20)).sort()).toEqual(["a", "b", "c"]);
  });
});
