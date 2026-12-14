import { create } from "zustand";
import { api, type Bot, type HubEvent, type Settings } from "../lib/ipc";
import { type Comment, type Data, longestWaiting, reduce, sameLine } from "./board";

export type View = { name: "board" } | { name: "agent"; id: string; tab?: "term" | "diff" } | { name: "bots"; bot?: string } | { name: "archive" } | { name: "spend" } | { name: "automations" } | { name: "race"; id: string } | { name: "settings" };
export type Modal = "new" | "palette" | null;

export interface Toast {
  id: number;
  text: string;
  /** Errors carry details and don't go away on their own. */
  detail?: string;
  error?: boolean;
  undo?: () => void;
}

interface AppState extends Data {
  loaded: boolean;
  projects: string[];
  bots: Bot[];
  settings: Settings;
  /** Diff comments not sent yet, by agent. */
  reviews: Record<string, Comment[]>;
  /** Writes, replaces or (with blank text) removes the comment of a line. */
  comment: (id: string, comment: Comment) => void;
  view: View;
  modal: Modal;
  filter: string | null;
  toasts: Toast[];
  apply: (event: HubEvent) => void;
  open: (view: View) => void;
  jumpOldest: () => void;
  refresh: () => Promise<void>;
  reloadBots: () => Promise<void>;
  resume: (id: string) => Promise<void>;
  toast: (toast: Omit<Toast, "id">) => void;
  dismiss: (id: number) => void;
  fail: (error: unknown, title?: string) => void;
}

const DEFAULT_SETTINGS: Settings = {
  default_agent: "claude",
  claude: { model: null, effort: null },
  codex: { model: null, effort: null },
  notifications: { needs_you: true, done: false },
  shortcuts: {},
  worktrees_dir: null,
  prices: {},
  auto_fix: { enabled: false, minutes: 3 },
  workers: { waiting_minutes: 10, quiet_minutes: 30 },
  saving: { enabled: false, claude: { model: "haiku", effort: "low" }, codex: { model: null, effort: "low" }, max_thread_messages: 10, max_live_agents: 4, brief: true },
};

let nextToast = 1;

export const useApp = create<AppState>((set, get) => ({
  agents: {},
  messages: [],
  loaded: false,
  projects: [],
  bots: [],
  settings: DEFAULT_SETTINGS,
  reviews: {},
  comment: (id, comment) =>
    set((s) => {
      const others = (s.reviews[id] ?? []).filter((c) => !sameLine(c, comment));
      return { reviews: { ...s.reviews, [id]: comment.text.trim() ? [...others, comment] : others } };
    }),
  view: { name: "board" },
  modal: null,
  filter: null,
  toasts: [],
  apply: (event) => set((s) => (event.type === "settings" ? { settings: event.settings } : reduce(s, event))),
  open: (view) => {
    const current = get().view;
    // Leaving a finished agent counts as "seen".
    if (current.name === "agent" && !(view.name === "agent" && view.id === current.id)) {
      void api.markSeen(current.id);
    }
    set({ view, modal: null });
  },
  jumpOldest: () => {
    const next = longestWaiting(Object.values(get().agents));
    if (next) get().open({ name: "agent", id: next.id });
    else get().toast({ text: "Nobody is waiting for you right now." });
  },
  refresh: async () => {
    const [agents, messages, projects, bots, settings] = await Promise.all([
      api.agents(),
      api.messages(),
      api.projects(),
      api.bots(),
      api.settings(),
    ]);
    set({ agents: Object.fromEntries(agents.map((a) => [a.id, a])), messages, projects, bots, settings, loaded: true });
  },
  reloadBots: async () => set({ bots: await api.bots() }),
  resume: (id) =>
    api
      .resume(id)
      .then((agent) => get().apply({ type: "agent", agent }))
      .catch((e) => get().fail(e, "Could not resume the agent")),
  toast: (toast) => {
    const id = nextToast++;
    // Errors stack up; a regular notice replaces the previous one.
    set((s) => ({ toasts: [...s.toasts.filter((t) => t.error), { ...toast, id }] }));
    if (!toast.error) setTimeout(() => get().dismiss(id), 6000);
  },
  dismiss: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
  fail: (error, title = "Something went wrong") => get().toast({ text: title, detail: String(error), error: true }),
}));
