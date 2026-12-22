import { INK } from "./palette";

export type Point = readonly [number, number];

/** A small canvas drawn in whole art pixels. */
export class PixelBuf {
  readonly canvas: HTMLCanvasElement;
  readonly ctx: CanvasRenderingContext2D;

  constructor(readonly w: number, readonly h: number) {
    this.canvas = document.createElement("canvas");
    this.canvas.width = w;
    this.canvas.height = h;
    this.ctx = this.canvas.getContext("2d", { willReadFrequently: true })!;
  }

  rect(x: number, y: number, w: number, h: number, color: string): this {
    this.ctx.fillStyle = color;
    this.ctx.fillRect(x, y, w, h);
    return this;
  }

  put(x: number, y: number, color: string): this {
    return this.rect(x, y, 1, 1, color);
  }

  /** A filled rectangle with a one pixel outline. */
  box(x: number, y: number, w: number, h: number, color: string, edge = INK): this {
    return this.rect(x, y, w, h, edge).rect(x + 1, y + 1, w - 2, h - 2, color);
  }

  /** A convex polygon, filled row by row: a canvas path would blur its edges. */
  poly(points: Point[], color: string): this {
    const ys = points.map((p) => p[1]);
    for (let y = Math.floor(Math.min(...ys)); y < Math.ceil(Math.max(...ys)); y++) {
      const at = y + 0.5;
      let left = Infinity;
      let right = -Infinity;
      points.forEach(([ax, ay], i) => {
        const [bx, by] = points[(i + 1) % points.length];
        if (ay === by || at < Math.min(ay, by) || at >= Math.max(ay, by)) return;
        const x = ax + ((at - ay) * (bx - ax)) / (by - ay);
        left = Math.min(left, x);
        right = Math.max(right, x);
      });
      const from = Math.round(left);
      const to = Math.round(right);
      if (to > from) this.rect(from, y, to - from, 1, color);
    }
    return this;
  }

  /** Draws a one pixel line of `color` around everything painted so far. */
  outline(color = INK): this {
    const { data } = this.ctx.getImageData(0, 0, this.w, this.h);
    const solid = (x: number, y: number) => x >= 0 && y >= 0 && x < this.w && y < this.h && data[(y * this.w + x) * 4 + 3] > 127;
    for (let y = 0; y < this.h; y++)
      for (let x = 0; x < this.w; x++)
        if (!solid(x, y) && (solid(x - 1, y) || solid(x + 1, y) || solid(x, y - 1) || solid(x, y + 1))) this.put(x, y, color);
    return this;
  }
}

/** The same colour, darker (`k` below 1) or lighter. */
export function shade(color: string, k: number): string {
  const n = parseInt(color.slice(1, 7), 16);
  const ch = (s: number) => Math.min(255, Math.round(((n >> s) & 255) * k)).toString(16).padStart(2, "0");
  return `#${ch(16)}${ch(8)}${ch(0)}`;
}

const cache = new Map<string, HTMLCanvasElement>();

/** Draws once per key. */
export function cached(key: string, w: number, h: number, draw: (b: PixelBuf) => void): HTMLCanvasElement {
  let out = cache.get(key);
  if (!out) {
    const b = new PixelBuf(w, h);
    draw(b);
    cache.set(key, (out = b.canvas));
  }
  return out;
}
