import { describe, expect, it } from "vitest";
import { actionFor, comboOf, type KeyPress } from "./shortcuts";

const press = (key: string, mods: Partial<KeyPress> = {}): KeyPress => ({
  key,
  ctrlKey: false,
  altKey: false,
  shiftKey: false,
  metaKey: false,
  ...mods,
});

describe("shortcuts", () => {
  it("writes a combination", () => {
    expect(comboOf(press("n", { ctrlKey: true }))).toBe("Ctrl N");
    expect(comboOf(press("B", { altKey: true, shiftKey: true }))).toBe("Alt Shift B");
    expect(comboOf(press("F2"))).toBe("F2");
  });

  it("refuses plain typing, lone modifiers and reserved keys", () => {
    expect(comboOf(press("n"))).toBeNull();
    expect(comboOf(press("N", { shiftKey: true }))).toBeNull();
    expect(comboOf(press("Control", { ctrlKey: true }))).toBeNull();
    expect(comboOf(press("c", { ctrlKey: true }))).toBeNull();
  });

  it("uses the user's choice over the default", () => {
    const ctrlN = press("n", { ctrlKey: true });
    expect(actionFor(ctrlN, {})).toBe("new_task");
    expect(actionFor(ctrlN, { new_task: "Ctrl T" })).toBeUndefined();
    expect(actionFor(press("t", { ctrlKey: true }), { new_task: "Ctrl T" })).toBe("new_task");
  });
});
