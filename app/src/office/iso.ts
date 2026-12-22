// The isometric projection. The plan and the sim stay on a square grid; only drawing goes through here.
import { TILE } from "./layout";

export const WALL_H = 60;
/** Room above the floor for the back walls and the sky over them. */
const TOP = WALL_H + 24;

interface Size {
  cols: number;
  rows: number;
}

export function artSize({ cols, rows }: Size) {
  return { w: (cols + rows) * TILE, h: ((cols + rows) * TILE) / 2 + TOP };
}

/** A point of the plan (art pixels, `z` up from the floor) to where it is drawn. */
export function toScreen({ rows }: Size, x: number, y: number, z = 0) {
  return { x: x - y + rows * TILE, y: (x + y) / 2 + TOP - z };
}

/** The point of the floor drawn at this pixel. */
export function toPlan({ rows }: Size, sx: number, sy: number) {
  const diff = sx - rows * TILE;
  const sum = (sy - TOP) * 2;
  return { x: (sum + diff) / 2, y: (sum - diff) / 2 };
}

/** The ground something stands on, for deciding what is drawn in front of what. */
export interface Box {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

function covers(back: Box, front: Box) {
  // Boxes that do not share a screen column cannot hide each other.
  if (back.x0 - back.y1 >= front.x1 - front.y0 || front.x0 - front.y1 >= back.x1 - back.y0) return false;
  return back.x1 <= front.x0 || back.y1 <= front.y0;
}

/**
 * Back to front. One depth number per item is not enough here: a long table is behind
 * whoever stands at one of its ends and in front of whoever stands behind the other.
 */
export function depthSort<T extends { box: Box }>(items: T[]): T[] {
  const near = (b: Box) => b.x0 + b.x1 + b.y0 + b.y1;
  const sorted = [...items].sort((a, b) => near(a.box) - near(b.box));
  const seen = new Set<T>();
  const out: T[] = [];
  const visit = (item: T) => {
    if (seen.has(item)) return;
    seen.add(item);
    for (const other of sorted) if (!seen.has(other) && covers(other.box, item.box)) visit(other);
    out.push(item);
  };
  sorted.forEach(visit);
  return out;
}
