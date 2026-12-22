// The office floor plan: one long hall (work, then kitchen and dining, then lounge), in tiles.
// It is a square grid; `iso.ts` is what makes it look isometric.

export const TILE = 16;

export type Dir = "down" | "up" | "left" | "right";
export type ZoneKind = "work" | "kitchen" | "hall" | "lounge";
export type SpotKind = "coffee" | "water" | "kitchen-seat" | "sofa" | "window" | "shelf";

export interface Tile {
  x: number;
  y: number;
}

/** An area of the hall with its own floor. */
export interface Zone {
  kind: ZoneKind;
  x: number;
  y: number;
  w: number;
  h: number;
}

export type FurnitureKind =
  | "desk" | "chair" | "stool" | "column" | "amphora" | "olive" | "brazier" | "lyre"
  | "long-table" | "low-table" | "chess" | "triclinium" | "rug" | "rug-cream"
  | "counter" | "oven" | "fountain" | "amphora-shelf" | "scroll-shelf";

export interface Furniture {
  kind: FurnitureKind;
  /** First tile of the footprint. */
  x: number;
  y: number;
  w: number;
  h: number;
  /** Whose desk this is. */
  owner?: string;
}

/** Something hanging on one of the two back walls. */
export interface WallItem {
  kind: "window" | "notice";
  /** `back` runs along x, `side` along y. */
  wall: "back" | "side";
  /** First tile it covers along its wall, and how many. */
  at: number;
  w: number;
}

export interface Seat {
  tile: Tile;
  dir: Dir;
}

export interface Spot extends Seat {
  id: string;
  kind: SpotKind;
}

export interface Office {
  cols: number;
  rows: number;
  zones: Zone[];
  walkable: boolean[];
  furniture: Furniture[];
  wallItems: WallItem[];
  /** Where each bot works, by name. */
  desks: Record<string, Seat>;
  spots: Spot[];
}

/**
 * Who sits where. A bot keeps its place for as long as it exists: newcomers take
 * the first place left empty by someone who is gone, or go to the end.
 */
export function seatOrder(saved: (string | null)[], names: string[]): (string | null)[] {
  const out = saved.map((n) => (n !== null && names.includes(n) ? n : null));
  for (const name of [...names].sort()) {
    if (out.includes(name)) continue;
    const hole = out.indexOf(null);
    if (hole >= 0) out[hole] = name;
    else out.push(name);
  }
  while (out.length && out[out.length - 1] === null) out.pop();
  return out;
}

/** Wall rows at the top; the floor starts below them. */
export const WALL_ROWS = 2;
/** Desks come in blocks of 3 by 3, filled row by row, so a new one never moves the others. */
const PER_ROW = 3;
const PER_BLOCK = 9;
const BLOCK_W = 9;
const FLOOR_ROWS = 13;
const HALL_W = 11;
const LOUNGE_W = 10;

export function buildOffice(order: (string | null)[]): Office {
  const count = Math.max(6, Math.ceil(order.length / PER_ROW) * PER_ROW);
  const blocks = Math.ceil(count / PER_BLOCK);
  const workW = blocks * BLOCK_W + 2;
  const rows = WALL_ROWS + FLOOR_ROWS + 1;
  const top = WALL_ROWS;

  const w0 = 1;
  const h0 = w0 + workW;
  const l0 = h0 + HALL_W;
  const cols = l0 + LOUNGE_W + 1;
  const zones: Zone[] = [
    { kind: "work", x: w0, y: top, w: workW, h: FLOOR_ROWS },
    { kind: "kitchen", x: h0, y: top, w: HALL_W, h: 4 },
    { kind: "hall", x: h0, y: top + 4, w: HALL_W, h: FLOOR_ROWS - 4 },
    { kind: "lounge", x: l0, y: top, w: LOUNGE_W, h: FLOOR_ROWS },
  ];

  const walkable = new Array<boolean>(cols * rows).fill(false);
  for (let ty = top; ty < rows - 1; ty++)
    for (let tx = w0; tx < cols - 1; tx++) walkable[ty * cols + tx] = true;

  const furniture: Furniture[] = [];
  const wallItems: WallItem[] = [];
  const spots: Spot[] = [];
  const desks: Record<string, Seat> = {};
  const put = (kind: FurnitureKind, fx: number, fy: number, w = 1, h = 1, solid = true, owner?: string) => {
    furniture.push({ kind, x: fx, y: fy, w, h, owner });
    if (solid)
      for (let ty = fy; ty < fy + h; ty++)
        for (let tx = fx; tx < fx + w; tx++) walkable[ty * cols + tx] = false;
  };
  const hang = (kind: WallItem["kind"], wall: WallItem["wall"], at: number, w: number) =>
    wallItems.push({ kind, wall, at, w });
  const spot = (kind: SpotKind, tx: number, ty: number, dir: Dir) =>
    spots.push({ id: `${kind}:${tx},${ty}`, kind, tile: { x: tx, y: ty }, dir });

  put("rug", w0 + 1, top + 1, workW - 2, 11, false);
  for (let slot = 0; slot < count; slot++) {
    const inBlock = slot % PER_BLOCK;
    const dx = w0 + 2 + Math.floor(slot / PER_BLOCK) * BLOCK_W + (inBlock % PER_ROW) * 3;
    const dy = top + 2 + Math.floor(inBlock / PER_ROW) * 4;
    const owner = order[slot] ?? undefined;
    put("desk", dx, dy, 2, 1, true, owner);
    put("chair", dx, dy - 1, 1, 1, false);
    if (owner) desks[owner] = { tile: { x: dx, y: dy - 1 }, dir: "down" };
  }
  hang("window", "side", top + 2, 2);
  hang("notice", "side", top + 5, 3);
  hang("window", "side", top + 9, 2);
  for (let x = w0 + 9; x + 2 <= h0; x += 9) hang("window", "back", x, 2);
  put("olive", w0, rows - 2);
  put("amphora", w0 + workW - 1, top);

  put("amphora-shelf", h0, top, 2, 1);
  put("counter", h0 + 2, top, 4, 1);
  spot("coffee", h0 + 4, top + 1, "up");
  put("oven", h0 + 6, top);
  spot("coffee", h0 + 6, top + 1, "up");
  put("fountain", h0 + 6, top + 3);
  spot("water", h0 + 6, top + 4, "up");
  spot("water", h0 + 5, top + 3, "right");
  hang("window", "back", h0 + 7, 2);
  put("scroll-shelf", h0 + 9, top, 2, 1);
  spot("shelf", h0 + 9, top + 1, "up");

  put("long-table", h0 + 2, top + 7, 6, 2);
  for (let i = 0; i < 3; i++) {
    put("stool", h0 + 2 + i * 2, top + 6, 1, 1, false);
    spot("kitchen-seat", h0 + 2 + i * 2, top + 6, "down");
    put("stool", h0 + 3 + i * 2, top + 9, 1, 1, false);
    spot("kitchen-seat", h0 + 3 + i * 2, top + 9, "up");
  }
  for (const [cx, cy] of [[0, 5], [0, 10], [10, 5], [10, 10]]) put("column", h0 + cx, top + cy);
  put("amphora", h0 + 8, rows - 2);
  put("amphora", h0 + 9, rows - 2);

  put("olive", l0, top);
  put("brazier", l0 + 2, top);
  put("rug-cream", l0 + 1, top + 1, 8, 8, false);
  put("triclinium", l0 + 3, top + 1, 4, 1);
  for (let i = 0; i < 4; i++) spot("sofa", l0 + 3 + i, top + 1, "down");
  hang("window", "back", l0 + 7, 2);
  spot("window", l0 + 7, top, "up");
  spot("window", l0 + 8, top, "up");
  put("low-table", l0 + 3, top + 4, 3, 1);
  put("chess", l0 + 3, top + 9, 2, 2);
  spot("shelf", l0 + 2, top + 9, "right");
  spot("shelf", l0 + 5, top + 10, "left");
  put("lyre", l0 + 7, top + 10);
  put("olive", l0 + 9, rows - 2);

  return { cols, rows, zones, walkable, furniture, wallItems, desks, spots };
}
