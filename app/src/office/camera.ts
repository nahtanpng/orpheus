/** Art pixel to device pixel: `screen = art * scale + (x, y)`. */
export interface Camera {
  scale: number;
  x: number;
  y: number;
}

export const MAX_SCALE = 12;

/** The whole office, centred, as large as it fits. */
export function fit(viewW: number, viewH: number, artW: number, artH: number): Camera {
  const scale = Math.min(MAX_SCALE, Math.max(0.5, Math.min(viewW / artW, viewH / artH) * 0.97));
  return { scale, x: Math.round((viewW - artW * scale) / 2), y: Math.round((viewH - artH * scale) / 2) };
}

/** To the next whole scale in or out, keeping the point (px, py) where it is. */
export function zoomAt(c: Camera, px: number, py: number, step: 1 | -1): Camera {
  const next = step > 0 ? Math.floor(c.scale) + 1 : Math.ceil(c.scale) - 1;
  const scale = Math.min(MAX_SCALE, Math.max(1, next));
  const k = scale / c.scale;
  return { scale, x: Math.round(px - (px - c.x) * k), y: Math.round(py - (py - c.y) * k) };
}
