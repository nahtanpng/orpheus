import type { Tile } from "./layout";

interface Grid {
  cols: number;
  rows: number;
  walkable: boolean[];
}

/**
 * Shortest way between two tiles, A* over the four neighbours, without `from`.
 * The ends may be blocked (a sofa is solid until someone sits on it). Null if there is no way.
 */
export function findPath(grid: Grid, from: Tile, to: Tile): Tile[] | null {
  const { cols, rows, walkable } = grid;
  const start = from.y * cols + from.x;
  const goal = to.y * cols + to.x;
  if (start === goal) return [];
  const came = new Map<number, number>();
  const cost = new Map<number, number>([[start, 0]]);
  const open: { at: number; f: number }[] = [{ at: start, f: 0 }];
  while (open.length) {
    let best = 0;
    for (let i = 1; i < open.length; i++) if (open[i].f < open[best].f) best = i;
    const { at } = open.splice(best, 1)[0];
    if (at === goal) {
      const path: Tile[] = [];
      for (let p = goal; p !== start; p = came.get(p)!) path.push({ x: p % cols, y: Math.floor(p / cols) });
      return path.reverse();
    }
    const x = at % cols;
    const y = Math.floor(at / cols);
    for (const [nx, ny] of [[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]]) {
      if (nx < 0 || ny < 0 || nx >= cols || ny >= rows) continue;
      const next = ny * cols + nx;
      if (!walkable[next] && next !== goal) continue;
      const g = cost.get(at)! + 1;
      if (g >= (cost.get(next) ?? Infinity)) continue;
      cost.set(next, g);
      came.set(next, at);
      open.push({ at: next, f: g + Math.abs(nx - to.x) + Math.abs(ny - to.y) });
    }
  }
  return null;
}
