// The night outside, the floors and the two back walls: everything that never moves.
import { artSize, toScreen, WALL_H } from "../iso";
import { type Office, TILE, type WallItem, WALL_ROWS, type ZoneKind } from "../layout";
import { PixelBuf, type Point, shade } from "./pixbuf";
import * as C from "./palette";

const SLAB = 12;
const FRIEZE = 12;

function floorTile(b: PixelBuf, o: Office, kind: ZoneKind, tx: number, ty: number) {
  const at = (x: number, y: number): Point => {
    const p = toScreen(o, x, y);
    return [p.x, p.y];
  };
  const tile = (inset: number, color: string) => {
    const x0 = tx * TILE + inset, y0 = ty * TILE + inset, x1 = (tx + 1) * TILE - inset, y1 = (ty + 1) * TILE - inset;
    b.poly([at(x0, y0), at(x1, y0), at(x1, y1), at(x0, y1)], color);
  };
  const odd = (tx + ty) % 2 === 1;
  switch (kind) {
    case "work":
      tile(0, C.TERRACOTTA_LINE);
      tile(1, odd ? C.TERRACOTTA : shade(C.TERRACOTTA, 1.06));
      break;
    case "kitchen":
      tile(0, shade(C.SALMON, 0.88));
      tile(1, odd ? C.SALMON : shade(C.SALMON, 1.05));
      break;
    case "hall":
      tile(0, odd ? C.MARBLE_SHADE : C.MARBLE);
      break;
    case "lounge":
      tile(0, C.TEAL_LINE);
      tile(1, odd ? C.TEAL : shade(C.TEAL, 1.1));
  }
}

/** Paints a one pixel column of a back wall. `u` runs along the wall in art pixels, `z` up from the floor. */
function wallPainter(b: PixelBuf, o: Office, wall: WallItem["wall"]) {
  const edge = wall === "back" ? WALL_ROWS * TILE : TILE;
  const at = (u: number) => (wall === "back" ? toScreen(o, u, edge) : toScreen(o, edge, u));
  const light = wall === "back" ? 1 : 0.94;
  return (u: number, z0: number, z1: number, color: string) => {
    const p = at(u);
    // On the side wall `u` grows to the left, so the column starts one pixel over.
    const x = wall === "back" ? p.x : p.x - 1;
    b.rect(x, Math.floor(p.y) - z1, 1, z1 - z0, shade(color, light));
  };
}

// A Greek key, 12 pixels wide, repeated along the top of the walls.
const KEY = [
  "111111111100", "100000000100", "101111110100", "101000010100",
  "101011010100", "101011110100", "101000000100", "101111111111",
];

function drawWall(b: PixelBuf, o: Office, wall: WallItem["wall"]) {
  const paint = wallPainter(b, o, wall);
  const from = wall === "back" ? TILE : WALL_ROWS * TILE;
  const to = (wall === "back" ? o.cols - 1 : o.rows - 1) * TILE;
  for (let u = from; u < to; u++) {
    paint(u, 0, WALL_H, C.CREAM);
    paint(u, 0, 7, C.CREAM_DEEP);
    paint(u, 7, 9, C.CREAM_SHADE);
    paint(u, WALL_H - FRIEZE, WALL_H, C.TEAL);
    const k = (u - from) % 12;
    KEY.forEach((row, i) => {
      if (row[k] === "1") paint(u, WALL_H - 3 - i, WALL_H - 2 - i, C.BRASS);
    });
    paint(u, WALL_H, WALL_H + 5, C.MARBLE);
    paint(u, WALL_H + 5, WALL_H + 6, C.INK);
    paint(u, WALL_H - FRIEZE - 1, WALL_H - FRIEZE, C.CREAM_DEEP);
  }
  for (const item of o.wallItems.filter((i) => i.wall === wall)) {
    const a = item.at * TILE + 3;
    const w = item.w * TILE - 6;
    for (let i = 0; i < w; i++) {
      const u = a + i;
      if (item.kind === "window") {
        const r = w / 2;
        const top = 28 + Math.round(Math.sqrt(Math.max(0, r * r - (i + 0.5 - r) ** 2)) * 0.75);
        paint(u, 11, top + 2, C.MARBLE);
        if (i < 2 || i >= w - 2) continue;
        paint(u, 14, top, C.NIGHT_SKY);
        paint(u, 14, 20, shade(C.NIGHT_SKY, 0.8));
        if (i > w * 0.55 && i < w * 0.55 + 4) paint(u, 30, 34, C.MOON);
        if (i === 6) paint(u, 24, 25, C.STAR);
        if (i === w - 7) paint(u, 21, 22, C.STAR);
      } else {
        paint(u, 14, 43, C.MAHOGANY);
        if (i < 2 || i >= w - 2) continue;
        paint(u, 16, 41, C.CREAM);
        if (i > 6 && i < w - 7 && i % 9 < 6)
          for (const z of [21, 26, 31]) paint(u, z, z + 2, C.BRONZE);
        if (i > 10 && i < w - 11) paint(u, 35, 37, C.CLAY);
      }
    }
  }
}

function drawSlab(b: PixelBuf, o: Office) {
  const x0 = TILE, x1 = (o.cols - 1) * TILE, y0 = WALL_ROWS * TILE, y1 = (o.rows - 1) * TILE;
  const p = (x: number, y: number, z: number): Point => {
    const s = toScreen(o, x, y, z);
    return [s.x, s.y];
  };
  b.poly([p(x0, y1, 0), p(x1, y1, 0), p(x1, y1, -SLAB), p(x0, y1, -SLAB)], C.CREAM_SHADE);
  b.poly([p(x1, y0, 0), p(x1, y1, 0), p(x1, y1, -SLAB), p(x1, y0, -SLAB)], C.CREAM_DEEP);
  for (let x = x0 + 4; x < x1 - 6; x += 12)
    b.poly([p(x, y1, -4), p(x + 7, y1, -4), p(x + 7, y1, -8), p(x, y1, -8)], C.SALMON);
  for (let y = y0 + 4; y < y1 - 6; y += 12)
    b.poly([p(x1, y, -4), p(x1, y + 7, -4), p(x1, y + 7, -8), p(x1, y, -8)], shade(C.SALMON, 0.82));
}

export function drawSurfaces(o: Office): HTMLCanvasElement {
  const { w, h } = artSize(o);
  const b = new PixelBuf(w, h);
  b.rect(0, 0, w, h, C.NIGHT);
  for (let i = 0, s = 9; i < (w * h) / 2600; i++) {
    s = (Math.imul(s, 1103515245) + 12345) >>> 0;
    const x = (s >>> 8) % w;
    s = (Math.imul(s, 1103515245) + 12345) >>> 0;
    b.put(x, (s >>> 8) % h, i % 4 ? C.NIGHT_SKY : C.STAR);
  }
  drawSlab(b, o);
  for (const z of o.zones)
    for (let tx = z.x; tx < z.x + z.w; tx++)
      for (let ty = z.y; ty < z.y + z.h; ty++) floorTile(b, o, z.kind, tx, ty);
  drawWall(b, o, "side");
  drawWall(b, o, "back");
  return b.canvas;
}
