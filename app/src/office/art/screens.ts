import type { Activity } from "../../store/office";
import { cached, type PixelBuf } from "./pixbuf";
import * as C from "./palette";

export type ScreenMode = "code" | "terminal" | "page" | "web" | "think" | "chat" | "alert" | "off";

const BY_ACTIVITY: Record<Activity, ScreenMode> = {
  typing: "code", terminal: "terminal", reading: "page", web: "web", thinking: "think",
  talking: "chat", asking: "alert", celebrating: "off", coffee: "off",
};

export const screenFor = (activity: Activity | undefined): ScreenMode => (activity ? BY_ACTIVITY[activity] : "off");

function content(b: PixelBuf, mode: ScreenMode, f: number) {
  switch (mode) {
    case "code": {
      const colors = [C.BLUE, C.GOLD, C.GREEN, C.RED];
      for (let i = 0; i < 3; i++) b.rect(4 + (i % 2) * 2, 4 + i * 2, f && i === 2 ? 4 : 7, 1, colors[i + f]);
      break;
    }
    case "terminal":
      b.rect(3, 3, 12, 8, C.INK).rect(4, 4, 7, 1, C.GREEN).rect(4, 6, 5, 1, C.GREEN);
      if (f) b.rect(4, 8, 2, 2, C.GREEN);
      break;
    case "page":
      b.rect(4, 3, 10, 8, C.LIGHT);
      for (let i = 0; i < 3; i++) b.rect(5, 4 + i * 2 + f, 8 - i, 1, C.GREY);
      break;
    case "web":
      b.rect(3, 3, 12, 8, C.LIGHT).rect(3, 3, 12, 2, C.BLUE);
      b.rect(5, 6, 4, 4, f ? C.GREEN : C.GOLD).rect(10, 7, 4, 1, C.GREY);
      break;
    case "think":
      for (let i = 0; i < 3; i++) b.rect(5 + i * 3, 6 - (i === f + 1 ? 1 : 0), 2, 2, C.PALE);
      break;
    case "chat":
      b.rect(4, 4, 7, 3, C.LIGHT).rect(7, 8, 7, 2, f ? C.BLUE : C.PALE);
      break;
    case "alert":
      b.rect(3, 3, 12, 8, f ? C.TURN : "#c96a28").rect(8, 4, 2, 4, C.TURN_INK).rect(8, 9, 2, 1, C.TURN_INK);
      break;
    case "off":
      b.put(5, 5, C.SLATE).put(6, 4, C.SLATE);
  }
}

export const MONITOR_W = 18;
export const MONITOR_H = 17;

export function monitor(mode: ScreenMode, frame: 0 | 1): HTMLCanvasElement {
  return cached(`monitor:${mode}:${frame}`, MONITOR_W, MONITOR_H, (b) => {
    b.box(1, 1, 16, 12, C.NAVY);
    content(b, mode, frame);
    b.rect(8, 13, 2, 3, C.INK).rect(5, 16, 8, 1, C.INK);
  });
}
