// Draws one frame of the office: art pixels scaled by the camera, names in screen pixels.
import { body, BODY_H, BODY_W, facing } from "./art/body";
import { furnitureSprite } from "./art/furniture";
import { bubble, iconFor } from "./art/icons";
import { cached } from "./art/pixbuf";
import { INK } from "./art/palette";
import { monitor, MONITOR_H, MONITOR_W, screenFor } from "./art/screens";
import { drawSurfaces } from "./art/surfaces";
import type { Camera } from "./camera";
import { artSize, type Box, depthSort, toScreen } from "./iso";
import { type Furniture, type Office, TILE } from "./layout";
import type { Character, Sim } from "./sim";

const HEAD = 16;
const FRAME_MS = 450;
const STEP_MS = 150;

/** How far off the floor a bot is: up on the couch when that is where it sits. */
function lift(office: Office, c: Character) {
  if (c.path.length || c.pose !== "sit") return 0;
  const on = office.furniture.some((f) => f.kind === "triclinium"
    && c.tile.x >= f.x && c.tile.x < f.x + f.w && c.tile.y >= f.y && c.tile.y < f.y + f.h);
  return on ? 10 : 0;
}

/** Where the bot's feet and the top of its head are drawn, in art pixels. */
function place(office: Office, c: Character) {
  const p = toScreen(office, c.x, c.y, lift(office, c));
  const seated = c.pose === "sit" || c.pose === "type" || c.pose === "sleep";
  const x = Math.round(p.x);
  const feet = Math.round(p.y) + 3;
  return { x, feet, top: feet - (seated ? 32 : 28) };
}

/** The bot under this point, the one drawn in front first. */
export function hit(office: Office, sim: Sim, x: number, y: number): Character | null {
  let found: Character | null = null;
  for (const c of sim.characters.values()) {
    const at = place(office, c);
    if (Math.abs(x - at.x) > HEAD / 2 + 1 || y < at.top || y > at.feet) continue;
    if (!found || c.x + c.y > found.x + found.y) found = c;
  }
  return found;
}

/** The ground a piece takes up when deciding what hides what. Seats only count their back. */
function footprint(f: Furniture): Box {
  const x0 = f.x * TILE, y0 = f.y * TILE;
  switch (f.kind) {
    case "chair": return { x0: x0 + 2, y0, x1: x0 + 14, y1: y0 + 3 };
    case "stool": return { x0: x0 + 2, y0, x1: x0 + 4, y1: y0 + 2 };
    case "triclinium": return { x0, y0, x1: x0 + f.w * TILE, y1: y0 + 3 };
    default: return { x0, y0, x1: x0 + f.w * TILE, y1: y0 + f.h * TILE };
  }
}

export class Renderer {
  private surfaces: HTMLCanvasElement;
  /** The frame at a whole scale, before it is brought down to the camera's. */
  private sharp = document.createElement("canvas");
  private heads = new Map<string, HTMLImageElement>();

  constructor(private office: Office, private avatarUrl: (avatar: string) => string) {
    this.surfaces = drawSurfaces(office);
  }

  private head(avatar: string, away: boolean): CanvasImageSource | null {
    let img = this.heads.get(avatar);
    if (!img) {
      img = new Image();
      img.src = this.avatarUrl(avatar);
      this.heads.set(avatar, img);
    }
    if (!img.complete || !img.naturalWidth) return null;
    const loaded = img;
    // From behind, the avatar is shaded: there is no face to show.
    return cached(`head:${away}:${avatar}`, HEAD, HEAD, (b) => {
      b.ctx.imageSmoothingEnabled = false;
      b.ctx.drawImage(loaded, 0, 0, HEAD, HEAD);
      if (away) {
        b.ctx.globalCompositeOperation = "source-atop";
        b.rect(0, 0, HEAD, HEAD, "#14151d8c");
      }
    });
  }

  draw(
    out: CanvasRenderingContext2D, cam: Camera, sim: Sim, now: number,
    avatars: Record<string, string>, hovered: string | null, dpr: number,
  ) {
    const office = this.office;
    // Between whole scales, pixels are enlarged to the next one and then smoothed down,
    // which keeps them even. Nearest neighbour alone would make some wider than others.
    const k = Math.ceil(cam.scale);
    const art = artSize(office);
    if (this.sharp.width !== art.w * k || this.sharp.height !== art.h * k) {
      this.sharp.width = art.w * k;
      this.sharp.height = art.h * k;
    }
    const ctx = this.sharp.getContext("2d")!;
    ctx.imageSmoothingEnabled = false;
    ctx.setTransform(k, 0, 0, k, 0, 0);
    ctx.drawImage(this.surfaces, 0, 0);

    const sprite = (f: Furniture) => {
      const s = furnitureSprite(f);
      const p = toScreen(office, f.x * TILE, f.y * TILE);
      ctx.drawImage(s.image, p.x + s.dx, p.y + s.dy);
    };
    const frame = sim.still ? 0 : ((Math.floor(now / FRAME_MS) % 2) as 0 | 1);
    const layers: { box: Box; paint: () => void }[] = [];
    for (const f of office.furniture) {
      if (f.kind.startsWith("rug")) {
        sprite(f);
        continue;
      }
      layers.push({
        box: footprint(f),
        paint: () => {
          sprite(f);
          if (f.kind !== "desk") return;
          const desk = f.owner ? office.desks[f.owner] : undefined;
          const owner = f.owner ? sim.characters.get(f.owner) : undefined;
          const atDesk = owner && desk && !owner.path.length && owner.tile.x === desk.tile.x && owner.tile.y === desk.tile.y;
          const mode = atDesk && owner.pose !== "sleep" ? screenFor(owner.activity) : "off";
          const p = toScreen(office, f.x * TILE + 24, f.y * TILE + 6, 13);
          ctx.save();
          ctx.translate(Math.round(p.x), Math.round(p.y));
          // Sheared, so the screen lies along the desk.
          ctx.transform(1, 0.5, 0, 1, 0, 0);
          ctx.drawImage(monitor(mode, frame), -MONITOR_W / 2, -MONITOR_H, MONITOR_W, MONITOR_H);
          ctx.restore();
        },
      });
    }
    for (const c of sim.characters.values()) {
      layers.push({
        box: { x0: c.x - 5, y0: c.y - 4, x1: c.x + 5, y1: c.y + 5 },
        paint: () => {
          const { x, feet, top } = place(office, c);
          const step = sim.still ? 0 : c.pose === "walk" ? Math.floor(now / STEP_MS) : frame;
          const { away, mirror } = facing(c.dir);
          const avatar = avatars[c.name];
          ctx.fillStyle = "#00000030";
          ctx.fillRect(x - 7, feet - 2, 14, 3);
          ctx.save();
          ctx.translate(x, 0);
          if (mirror) ctx.scale(-1, 1);
          ctx.drawImage(body(c.pose, away, step, avatar), -BODY_W / 2, top + HEAD - 2, BODY_W, BODY_H);
          const head = this.head(avatar, away);
          if (head) ctx.drawImage(head, -HEAD / 2, top + (c.pose === "sleep" ? 3 : 0));
          ctx.restore();
        },
      });
    }
    for (const l of depthSort(layers)) l.paint();

    out.setTransform(1, 0, 0, 1, 0, 0);
    out.clearRect(0, 0, out.canvas.width, out.canvas.height);
    out.imageSmoothingEnabled = cam.scale !== k;
    out.imageSmoothingQuality = "high";
    out.drawImage(this.sharp, cam.x, cam.y, art.w * cam.scale, art.h * cam.scale);
    out.font = `${10 * dpr}px "JetBrains Mono", monospace`;
    out.textAlign = "center";
    out.textBaseline = "middle";
    for (const c of sim.characters.values()) {
      const at = place(office, c);
      const text = c.name.length > 14 ? `${c.name.slice(0, 13)}…` : c.name;
      const w = out.measureText(text).width + 10 * dpr;
      const h = 15 * dpr;
      const x = cam.x + at.x * cam.scale;
      const y = cam.y + at.top * cam.scale - h / 2 - 2 * dpr;
      out.fillStyle = c.name === hovered ? INK : "#1c1530d9";
      out.beginPath();
      out.roundRect(x - w / 2, y - h / 2, w, h, 4 * dpr);
      out.fill();
      out.fillStyle = c.name === hovered ? "#ffffff" : "#efe5cf";
      out.fillText(text, x, y);
      const icon = iconFor(c.activity, c.pose);
      if (!icon) continue;
      const s = cam.scale;
      out.imageSmoothingEnabled = false;
      out.drawImage(bubble(icon, frame), Math.round(x - 8.5 * s), Math.round(y - h / 2 - 16 * s), 17 * s, 16 * s);
    }
  }
}
