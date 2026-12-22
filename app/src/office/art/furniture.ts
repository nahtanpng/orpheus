// Every piece is modelled in its own footprint (x and y on the floor, z up) and projected once.
import { type Furniture, type FurnitureKind, TILE } from "../layout";
import { cached, type PixelBuf, type Point, shade } from "./pixbuf";
import * as C from "./palette";

/** Drawing in a piece's own coordinates. */
class Model {
  constructor(private b: PixelBuf, private ox: number, private oy: number) {}

  private at(x: number, y: number, z: number): Point {
    return [x - y + this.ox, (x + y) / 2 - z + this.oy];
  }

  /** A block, with its top and the two sides that face the camera. */
  prism(x0: number, y0: number, x1: number, y1: number, z0: number, z1: number, color: string): this {
    const p = (x: number, y: number, z: number) => this.at(x, y, z);
    this.b.poly([p(x0, y1, z1), p(x1, y1, z1), p(x1, y1, z0), p(x0, y1, z0)], shade(color, 0.82));
    this.b.poly([p(x1, y0, z1), p(x1, y1, z1), p(x1, y1, z0), p(x1, y0, z0)], shade(color, 0.64));
    return this.flat(x0, y0, x1, y1, z1, color);
  }

  /** A flat patch lying at height `z`. */
  flat(x0: number, y0: number, x1: number, y1: number, z: number, color: string): this {
    this.b.poly([this.at(x0, y0, z), this.at(x1, y0, z), this.at(x1, y1, z), this.at(x0, y1, z)], color);
    return this;
  }

  /** A patch on the side that faces down and to the left. */
  front(x0: number, x1: number, y: number, z0: number, z1: number, color: string): this {
    this.b.poly([this.at(x0, y, z1), this.at(x1, y, z1), this.at(x1, y, z0), this.at(x0, y, z0)], color);
    return this;
  }

  /** Something turned on a lathe: one radius per pixel of height, from `z0` up. */
  turned(x: number, y: number, z0: number, radii: number[], color: string): this {
    radii.forEach((r, i) => {
      const [cx, cy] = this.at(x, y, z0 + i);
      const left = Math.round(cx - r);
      const w = Math.max(1, Math.round(r * 2));
      this.b.rect(left, Math.round(cy), w, 1, color);
      const dark = Math.round(w / 3);
      if (dark && w > 1) this.b.rect(left + w - dark, Math.round(cy), dark, 1, shade(color, 0.72));
    });
    return this;
  }
}

const run = (n: number, r: number) => Array<number>(n).fill(r);
const POT = [2, 3, 4, 5, 6, 6, 7, 7, 7, 7, 6, 6, 5, 4, 3, 2, 2, 2, 3, 4];

interface Art {
  /** How far the drawing rises above the floor. */
  up: number;
  draw: (m: Model, w: number, h: number) => void;
}

function rug(edge: string, field: string, line: string): Art {
  return {
    up: 0,
    draw: (m, w, h) => {
      m.flat(0, 0, w, h, 0, edge).flat(3, 3, w - 3, h - 3, 0, line).flat(5, 5, w - 5, h - 5, 0, field);
    },
  };
}

const ART: Record<FurnitureKind, Art> = {
  rug: rug(C.PURPLE_DEEP, C.PURPLE, C.BRASS_DARK),
  "rug-cream": rug(C.CREAM_SHADE, C.CREAM, C.CREAM_DEEP),
  desk: { up: 22, draw: (m) => {
    m.prism(3, 3, 7, 13, 0, 10, C.STONE).prism(25, 3, 29, 13, 0, 10, C.STONE);
    m.prism(0, 0, 32, 16, 10, 13, C.MARBLE);
    m.front(0, 32, 16, 10, 11, C.BRASS);
    m.flat(4, 8, 15, 14, 13, C.PLUM);
    m.prism(28, 10, 31, 14, 13, 19, C.CLAY);
  } },
  chair: { up: 30, draw: (m) => {
    m.prism(2, 0, 14, 3, 0, 28, C.BRONZE_LIGHT);
    m.front(4, 12, 3, 16, 25, C.PURPLE);
  } },
  stool: { up: 12, draw: (m) => {
    m.prism(7, 7, 9, 9, 0, 7, C.BRONZE);
    m.prism(3, 3, 13, 13, 7, 10, C.PURPLE);
  } },
  column: { up: 68, draw: (m) => {
    m.prism(1, 1, 15, 15, 0, 6, C.MARBLE_SHADE);
    m.turned(8, 8, 6, run(52, 4.5), C.STONE);
    m.prism(0, 0, 16, 16, 58, 65, C.MARBLE);
    m.front(1, 4, 16, 56, 61, C.BRASS).front(12, 15, 16, 56, 61, C.BRASS);
  } },
  amphora: { up: 24, draw: (m) => {
    m.turned(8, 8, 0, POT, C.CLAY).turned(8, 8, 8, [7, 7], C.PLUM);
  } },
  olive: { up: 56, draw: (m) => {
    m.turned(8, 8, 0, [...run(12, 6), 7, 7, 7], C.CLAY);
    m.turned(8, 8, 15, run(14, 1.5), C.MAHOGANY);
    m.turned(8, 8, 25, [5, 9, 11, 13, 13, 14, 14, 14, 13, 13, 12, 11, 12, 13, 12, 11, 10, 9, 8, 7, 5, 3], C.LEAF);
    m.turned(5, 8, 36, [2, 3, 3, 2], C.LEAF_LIGHT).turned(10, 5, 30, [2, 3, 3, 2], C.LEAF_LIGHT);
  } },
  brazier: { up: 48, draw: (m) => {
    m.prism(3, 7, 5, 9, 0, 20, C.BRONZE).prism(11, 7, 13, 9, 0, 20, C.BRONZE).prism(7, 11, 9, 13, 0, 20, C.BRONZE);
    m.turned(8, 8, 20, [4, 6, 7, 8, 8, 8], C.BRONZE_LIGHT);
    m.turned(8, 8, 26, [7, 7, 7, 6, 6, 5, 5, 4, 4, 3, 3, 2, 2, 1, 1], C.FLAME);
    m.turned(8, 8, 26, [4, 4, 4, 3, 3, 2, 2, 1], C.FLAME_LIGHT);
  } },
  lyre: { up: 46, draw: (m) => {
    m.prism(1, 1, 15, 15, 0, 12, C.MARBLE);
    m.turned(8, 8, 12, [4, 7, 8, 8, 7], C.BRONZE_LIGHT);
    m.prism(2, 7, 4, 9, 16, 38, C.BRASS).prism(12, 7, 14, 9, 16, 38, C.BRASS);
    m.prism(2, 7, 14, 9, 33, 36, C.BRASS);
    for (const x of [6, 8, 10]) m.front(x, x + 1, 9, 17, 33, C.LIGHT);
  } },
  "long-table": { up: 26, draw: (m, w, h) => {
    m.prism(10, 8, 18, h - 8, 0, 11, C.STONE).prism(w - 18, 8, w - 10, h - 8, 0, 11, C.STONE);
    m.prism(0, 0, w, h, 11, 15, C.MARBLE);
    m.flat(3, 3, w - 3, h - 3, 15, C.BRASS).flat(4, 4, w - 4, h - 4, 15, C.MARBLE);
    m.turned(26, 16, 15, [6, 7, 7], C.BRONZE_LIGHT).turned(26, 16, 18, [5, 5, 4, 2], C.PURPLE);
    m.turned(48, 15, 15, run(10, 3.5), C.CLAY);
    m.turned(64, 17, 15, [6, 7, 7, 6, 6], C.BRASS_DARK);
    m.turned(76, 12, 15, run(6, 2), C.BRASS);
  } },
  "low-table": { up: 24, draw: (m, w, h) => {
    m.prism(3, 4, 6, 7, 0, 9, C.BRONZE).prism(w - 6, 4, w - 3, 7, 0, 9, C.BRONZE);
    m.prism(3, h - 4, 6, h - 1, 0, 9, C.BRONZE).prism(w - 6, h - 4, w - 3, h - 1, 0, 9, C.BRONZE);
    m.prism(0, 1, w, h, 9, 12, C.BRONZE_LIGHT);
    m.turned(14, 8, 12, run(10, 3), C.CLAY);
    m.turned(32, 9, 12, run(8, 3), C.BRASS);
  } },
  chess: { up: 28, draw: (m, w, h) => {
    m.turned(w / 2, h / 2, 0, [10, 10, 9, 7, ...run(9, 5)], C.STONE);
    m.prism(0, 0, w, h, 13, 16, C.MARBLE);
    for (let i = 0; i < 5; i++)
      for (let j = 0; j < 5; j++)
        if ((i + j) % 2) m.flat(1 + i * 6, 1 + j * 6, 7 + i * 6, 7 + j * 6, 16, C.TEAL);
    m.turned(10, 22, 16, run(10, 2.5), C.PLUM).turned(5, 8, 16, run(6, 2.5), C.PLUM);
    m.turned(24, 6, 16, run(7, 2.5), C.CLAY).turned(27, 20, 16, run(7, 2.5), C.CLAY);
  } },
  triclinium: { up: 34, draw: (m, w, h) => {
    m.prism(2, h - 3, 5, h, 0, 5, C.BRASS_DARK).prism(w - 5, h - 3, w - 2, h, 0, 5, C.BRASS_DARK);
    m.prism(0, 0, w, 4, 4, 27, C.BRONZE_LIGHT);
    m.prism(0, 4, w, h, 4, 9, C.MAHOGANY);
    m.prism(0, 4, w, h, 9, 14, C.TEAL);
    for (let x = 4; x < w - 4; x += 8) m.front(x, x + 4, h, 10, 12, C.BRASS);
    m.prism(0, 0, 10, h, 9, 24, C.PURPLE_DEEP);
    m.prism(2, 2, 8, h - 2, 24, 27, C.BRASS);
    m.prism(w - 16, 5, w - 3, h - 1, 14, 18, C.CLAY);
  } },
  counter: { up: 40, draw: (m, w) => {
    m.prism(0, 0, w, 14, 0, 19, C.CLAY);
    for (let x = 3; x < w - 8; x += 20)
      m.front(x, x + 15, 14, 3, 15, shade(C.CLAY, 0.68)).front(x + 6, x + 9, 14, 8, 11, C.BRASS);
    m.prism(0, 0, w, 15, 19, 23, C.MARBLE);
    m.prism(6, 3, 24, 11, 23, 25, C.TEAL);
    m.turned(40, 7, 23, [...run(8, 5), 6, 3, 2], C.BRASS_DARK);
    m.turned(52, 9, 23, [2, 3, 3, 2], C.LEAF_LIGHT).turned(57, 7, 23, [2, 3, 3, 2], C.FLAME);
  } },
  oven: { up: 54, draw: (m) => {
    m.prism(0, 0, 16, 16, 0, 21, C.STONE);
    m.turned(8, 8, 21, [6, 7, 8, 8, 8, 8, 8, 8, 7, 7, 6, 5, 4, ...run(9, 2.5)], C.CLAY);
    m.turned(6, 12, 25, [3, 3, 3, 2, 2, 1], C.PLUM).turned(6, 12, 25, [2, 2, 1], C.FLAME_LIGHT);
  } },
  fountain: { up: 50, draw: (m) => {
    m.turned(8, 8, 0, run(10, 8), C.STONE);
    m.turned(8, 8, 10, [8, 8], C.MARBLE);
    m.flat(3, 3, 13, 13, 12, C.AQUA);
    m.turned(8, 8, 12, run(17, 2.5), C.STONE);
    m.turned(8, 8, 29, [4, 6, 6], C.MARBLE);
    m.turned(8, 8, 32, run(10, 0.5), C.AQUA);
    m.turned(3.5, 12.5, 13, run(17, 0.5), C.AQUA).turned(12.5, 3.5, 13, run(17, 0.5), C.AQUA);
  } },
  "amphora-shelf": { up: 60, draw: (m, w) => {
    m.prism(0, 0, w, 13, 0, 56, C.MAHOGANY);
    const jars = [C.CLAY, C.BRASS, C.TEAL_LINE, C.FLAME];
    for (let row = 0; row < 3; row++) {
      const z = row * 17;
      m.front(2, w - 2, 13, 4 + z, 19 + z, C.PLUM);
      for (let x = 5, i = row; x < w - 3; x += 7, i++)
        m.front(x, x + 4, 13, 5 + z, 14 + z, jars[i % 4]).front(x + 1, x + 3, 13, 14 + z, 17 + z, jars[i % 4]);
    }
  } },
  "scroll-shelf": { up: 60, draw: (m, w) => {
    m.prism(0, 0, w, 13, 0, 51, C.MAHOGANY);
    m.prism(0, 0, w, 14, 51, 56, C.MARBLE);
    for (let row = 0; row < 3; row++) {
      const z = row * 16;
      m.front(2, w - 2, 13, 4 + z, 17 + z, C.PLUM);
      for (let x = 4, i = row; x < w - 5; x += 6, i++)
        for (let k = 0; k <= i % 2; k++) m.front(x, x + 4, 13, 5 + z + k * 5, 9 + z + k * 5, C.CREAM_SHADE);
    }
  } },
};

/** A piece's sprite, and the offset of its top-left corner from where the back corner of its footprint is drawn. */
export function furnitureSprite(f: Furniture) {
  const { up, draw } = ART[f.kind];
  const w = f.w * TILE;
  const h = f.h * TILE;
  const pad = 2;
  return {
    image: cached(`${f.kind}:${f.w}x${f.h}`, w + h + pad * 2, (w + h) / 2 + up + pad * 2, (b) => {
      draw(new Model(b, h + pad, up + pad), w, h);
      if (!f.kind.startsWith("rug")) b.outline();
    }),
    dx: -h - pad,
    dy: -up - pad,
  };
}
