import { describe, expect, it } from "vitest";
import { wrapFocus } from "./focus";

describe("wrapFocus", () => {
  it("wraps at both ends and leaves the middle to the browser", () => {
    expect(wrapFocus(3, 2, false)).toBe(0);
    expect(wrapFocus(3, 0, true)).toBe(2);
    expect(wrapFocus(3, 1, false)).toBeNull();
    expect(wrapFocus(3, 1, true)).toBeNull();
  });

  it("brings focus in from the dialog itself or from outside", () => {
    expect(wrapFocus(3, -1, false)).toBe(0);
    expect(wrapFocus(3, -1, true)).toBe(2);
  });

  it("keeps a single control focused and a dialog with none", () => {
    expect(wrapFocus(1, 0, false)).toBe(0);
    expect(wrapFocus(1, 0, true)).toBe(0);
    expect(wrapFocus(0, -1, false)).toBeNull();
  });
});
