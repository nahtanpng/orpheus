/**
 * Where Tab should go in a dialog that keeps focus inside it. `current` is the
 * index of the focused control among `count`, or -1 when focus is on the dialog
 * itself or outside it. Returns the index to focus, or null to let the browser
 * move on to the next control as usual.
 */
export function wrapFocus(count: number, current: number, backwards: boolean): number | null {
  if (count === 0) return null;
  if (current === -1) return backwards ? count - 1 : 0;
  if (backwards && current === 0) return count - 1;
  if (!backwards && current === count - 1) return 0;
  return null;
}
