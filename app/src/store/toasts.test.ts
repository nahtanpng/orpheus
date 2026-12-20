import { describe, expect, it } from "vitest";
import { addToast, describeError, MAX_ERRORS, type Toast } from "./toasts";

const error = (text: string, detail = "") => ({ text, detail, error: true });

describe("addToast", () => {
  it("shows a notice next to errors instead of hiding it", () => {
    let list: Toast[] = addToast([], error("Failed"), 1);
    list = addToast(list, { text: "Archived" }, 2);
    expect(list.map((t) => t.text)).toEqual(["Failed", "Archived"]);
  });

  it("replaces the previous notice and keeps the errors", () => {
    let list = addToast([], error("Failed"), 1);
    list = addToast(list, { text: "One" }, 2);
    list = addToast(list, { text: "Two" }, 3);
    expect(list.map((t) => t.text)).toEqual(["Failed", "Two"]);
  });

  it("counts the same error instead of stacking it", () => {
    let list: Toast[] = [];
    for (let id = 1; id <= 40; id++) list = addToast(list, error("Could not send", "closed"), id);
    expect(list).toHaveLength(1);
    expect(list[0].count).toBe(40);
  });

  it("keeps only the latest errors", () => {
    let list: Toast[] = [];
    for (let id = 1; id <= MAX_ERRORS + 2; id++) list = addToast(list, error(`E${id}`), id);
    expect(list.map((t) => t.text)).toEqual(["E3", "E4", "E5"]);
  });

  it("tells errors with other details apart", () => {
    let list = addToast([], error("Failed", "a"), 1);
    list = addToast(list, error("Failed", "b"), 2);
    expect(list).toHaveLength(2);
  });
});

describe("describeError", () => {
  it("reads errors, strings and objects", () => {
    expect(describeError(new Error("no daemon"))).toBe("no daemon");
    expect(describeError("Error: boom ")).toBe("boom");
    expect(describeError({ message: "x" })).toBe('{"message":"x"}');
    expect(describeError("")).toBe("Unknown error");
    expect(describeError(undefined)).toBe("Unknown error");
  });
});
