/** One line of a context menu. `danger` marks what can't be undone; `separator` draws a rule instead. */
export type MenuItem =
  | { separator: true }
  | { label: string; run: () => void; danger?: boolean; disabled?: boolean };

/** Where a menu of this size goes so it stays inside the window, given where it was asked for. */
export function placeMenu(x: number, y: number, width: number, height: number, viewW: number, viewH: number, margin = 8) {
  return {
    left: Math.max(margin, Math.min(x, viewW - width - margin)),
    top: Math.max(margin, Math.min(y, viewH - height - margin)),
  };
}

/** The same menu without rules that lead nowhere: none at the ends, none twice in a row. */
export function tidy(items: MenuItem[]): MenuItem[] {
  const out: MenuItem[] = [];
  for (const item of items) {
    if ("separator" in item && (out.length === 0 || "separator" in out[out.length - 1])) continue;
    out.push(item);
  }
  if (out.length && "separator" in out[out.length - 1]) out.pop();
  return out;
}
