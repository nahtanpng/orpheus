import { beforeEach, describe, expect, it, vi } from "vitest";
import { api, type ProjectTerminal, type Settings } from "../lib/ipc";
import { useApp } from "./app";

const one: ProjectTerminal = { id: "1", project: "/p", name: "Terminal 1" };
const two: ProjectTerminal = { id: "2", project: "/p", name: "Terminal 2" };
const state = () => useApp.getState();

beforeEach(() => {
  vi.restoreAllMocks();
  useApp.setState({ terminals: [], agents: {}, view: { name: "board" }, toasts: [] });
});

describe("project terminals", () => {
  it("shows the terminal it opened, listed once", async () => {
    vi.spyOn(api, "openTerminal").mockResolvedValue(one);
    state().apply({ type: "terminal_opened", terminal: one });
    await state().openTerminal("/p");
    expect(state().terminals).toEqual([one]);
    expect(state().view).toEqual({ name: "terminal", id: "1" });
    expect(state().agents).toEqual({});
  });

  it("stays put and says why when it can't open one", async () => {
    vi.spyOn(api, "openTerminal").mockRejectedValue("no folder");
    await state().openTerminal("/p");
    expect(state().view).toEqual({ name: "board" });
    expect(state().toasts[0]).toMatchObject({ error: true, detail: "no folder" });
  });

  it("goes to the board only when the one on screen closes", () => {
    useApp.setState({ terminals: [one, two], view: { name: "terminal", id: "1" } });
    state().apply({ type: "terminal_closed", id: "2" });
    expect(state().view).toEqual({ name: "terminal", id: "1" });
    state().apply({ type: "terminal_closed", id: "1" });
    expect(state().terminals).toEqual([]);
    expect(state().view).toEqual({ name: "board" });
  });

  it("does not outlive the daemon, nor needs one that knows it", async () => {
    for (const list of ["agents", "messages", "projects", "bots", "usage"] as const) vi.spyOn(api, list).mockResolvedValue([]);
    vi.spyOn(api, "settings").mockResolvedValue({} as Settings);
    const listed = vi.spyOn(api, "terminals").mockResolvedValue([one]);
    useApp.setState({ terminals: [one], view: { name: "terminal", id: "1" } });
    await state().refresh();
    expect(state().view).toEqual({ name: "terminal", id: "1" });
    listed.mockRejectedValue("unknown method: list_terminals");
    await state().refresh();
    expect(state().terminals).toEqual([]);
    expect(state().view).toEqual({ name: "board" });
  });
});
