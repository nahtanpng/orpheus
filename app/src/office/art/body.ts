// The body under a bot's avatar: a tunic in its god's colour. Drawn facing the right of the
// screen and mirrored for the left. 20 wide so raised arms fit; the head is drawn apart.
import type { Dir } from "../layout";
import type { Pose } from "../sim";
import { cached, type PixelBuf, shade } from "./pixbuf";
import * as C from "./palette";

export const BODY_W = 20;
export const BODY_H = 16;

interface Outfit {
  tunic: string;
  /** The sash and hem. */
  trim: string;
  /** A bronze breastplate over the tunic. */
  armor?: boolean;
}

const OUTFITS: Record<string, Outfit> = {
  aphrodite: { tunic: "#ff86b3", trim: "#fff0f5" },
  apollo: { tunic: "#e59a1f", trim: "#fff3b0" },
  ares: { tunic: "#c0392f", trim: "#e6b84c", armor: true },
  artemis: { tunic: "#4f8a5b", trim: "#d7dcf0" },
  athena: { tunic: "#2b93a8", trim: "#f6f4ee", armor: true },
  dionysus: { tunic: "#9b5de5", trim: "#5fbf5a" },
  hades: { tunic: "#4b3b7a", trim: "#6fe7ff" },
  hephaestus: { tunic: "#a9763e", trim: "#e8742a", armor: true },
  hera: { tunic: "#d9536a", trim: "#ffd23f" },
  hermes: { tunic: "#c25f1f", trim: "#ffe9d2" },
  poseidon: { tunic: "#1c7c99", trim: "#ffd23f" },
  zeus: { tunic: "#f3efe4", trim: "#ffd23f" },
};
const PLAIN: Outfit = { tunic: "#8d93a8", trim: "#f6f4ee" };

const SKIN = "#f0b98d";
const SANDAL = "#7a4a28";

function draw(b: PixelBuf, pose: Pose, away: boolean, frame: number, o: Outfit) {
  const arm = (x: number, y: number, h: number) => b.box(x, y, 4, h, SKIN).rect(x + 1, y + 1, 2, 2, o.tunic);
  const leg = (x: number, lift: number) => {
    b.box(x, 11, 4, 5 - lift, SKIN);
    b.rect(x + 1, 14 - lift, 3, 1, SANDAL);
  };
  const seated = pose === "sit" || pose === "type" || pose === "sleep";
  if (!seated) {
    const step = pose === "walk" ? [0, 2, 0, -2][frame % 4] : 0;
    leg(6, Math.max(0, step));
    leg(10, Math.max(0, -step));
  }
  b.box(5, 0, 10, seated ? 14 : 13, o.tunic);
  b.rect(6, seated ? 12 : 11, 8, 1, o.trim);
  b.rect(6, 7, 8, 1, C.BRASS);
  if (away) b.rect(6, 1, 8, 6, shade(o.tunic, 0.82));
  else if (o.armor) b.rect(6, 1, 8, 6, C.BRONZE_LIGHT).rect(7, 2, 3, 2, C.BRASS);
  else for (let i = 0; i < 6; i++) b.rect(6 + i, 1 + i, 3, 1, o.trim);

  const f = frame % 2;
  switch (pose) {
    case "type":
      arm(2, f ? 2 : 1, 7);
      arm(14, f ? 1 : 2, 7);
      break;
    case "wave":
      arm(2, 1, 8);
      arm(f ? 16 : 15, 0, 5);
      break;
    case "cheer":
      arm(f ? 1 : 2, 0, 5);
      arm(f ? 15 : 14, 0, 5);
      break;
    case "coffee":
      arm(2, 1, 8);
      arm(14, 1, 6);
      if (!away) b.box(13, f ? 4 : 5, 6, 6, C.CLAY);
      break;
    case "walk": {
      const swing = [0, 1, 0, -1][frame % 4];
      arm(2, 1, 8 + swing);
      arm(14, 1, 8 - swing);
      break;
    }
    default:
      arm(2, 1, 8);
      arm(14, 1, 8);
  }
}

/** On screen +x goes down-right and +y down-left. This is how that looks from the camera. */
export function facing(dir: Dir) {
  return { away: dir === "up" || dir === "left", mirror: dir === "down" || dir === "left" };
}

export function body(pose: Pose, away: boolean, frame: number, avatar: string): HTMLCanvasElement {
  const f = frame % (pose === "walk" ? 4 : 2);
  return cached(`body:${pose}:${away}:${f}:${avatar}`, BODY_W, BODY_H, (b) => draw(b, pose, away, f, OUTFITS[avatar] ?? PLAIN));
}
