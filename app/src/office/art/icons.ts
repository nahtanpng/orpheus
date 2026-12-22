import type { Activity } from "../../store/office";
import type { Pose } from "../sim";
import { cached, type PixelBuf } from "./pixbuf";
import * as C from "./palette";

type Icon = "alert" | "zzz" | "check" | "talk" | "coffee";

export function iconFor(activity: Activity, pose: Pose): Icon | null {
  if (pose === "sleep") return "zzz";
  if (activity === "asking") return "alert";
  if (activity === "celebrating") return "check";
  if (activity === "talking") return "talk";
  return pose === "coffee" ? "coffee" : null;
}

function draw(b: PixelBuf, icon: Icon, f: number) {
  const alert = icon === "alert";
  b.box(0, 0, 17, 14, alert ? C.TURN : C.LIGHT).rect(7, 14, 3, 1, C.INK).put(8, 15, C.INK);
  switch (icon) {
    case "alert":
      b.rect(7, 3, 3, 5, C.TURN_INK).rect(7, 9, 3, 2, C.TURN_INK);
      break;
    case "zzz":
      b.rect(4, 5 - f, 5, 1, C.SLATE).put(7, 6 - f, C.SLATE).put(6, 7 - f, C.SLATE).put(5, 8 - f, C.SLATE).rect(4, 9 - f, 5, 1, C.SLATE);
      b.rect(10, 3 + f, 4, 1, C.SLATE).put(12, 4 + f, C.SLATE).put(11, 5 + f, C.SLATE).rect(10, 6 + f, 4, 1, C.SLATE);
      break;
    case "check":
      b.rect(4, 7, 2, 2, C.GREEN_DARK).rect(6, 9, 2, 2, C.GREEN_DARK).rect(8, 7, 2, 2, C.GREEN_DARK).rect(10, 5, 2, 2, C.GREEN_DARK).rect(12, 3, 2, 2, C.GREEN_DARK);
      break;
    case "talk":
      for (let i = 0; i < 3; i++) b.rect(3 + i * 4, i === f + 1 ? 5 : 6, 3, 3, C.SLATE);
      break;
    case "coffee":
      b.box(4, 5, 8, 7, C.WOOD_DARK).rect(12, 7, 2, 3, C.INK).put(6, 3 - f, C.GREY).put(9, 2 + f, C.GREY);
  }
}

export function bubble(icon: Icon, frame: 0 | 1): HTMLCanvasElement {
  return cached(`bubble:${icon}:${frame}`, 17, 16, (b) => draw(b, icon, frame));
}
