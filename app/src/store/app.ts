import { create } from "zustand";
import { setLanguage, t } from "../i18n";
import { api, type Bot, type Catalog, type HubEvent, type ProjectTerminal, type Settings } from "../lib/ipc";
import { type Comment, type Data, longestWaiting, reduce, sameLine } from "./board";
import type { MenuItem } from "../lib/menu";
import { type ChatBox, EMPTY_BOX } from "./chat";
import type { Family } from "./models";
import { agentLeft } from "./orchestration";
import { addToast, describeError, type Toast } from "./toasts";

export type View = { name: "board" } | { name: "agent"; id: string; tab?: "diff" } | { name: "bots"; bot?: string } | { name: "office" } | { name: "orchestration"; agent?: string } | { name: "archive" } | { name: "spend" } | { name: "automations" } | { name: "race"; id: string } | { name: "terminal"; id: string } | { name: "settings" };
export type Modal = "new" | "palette" | null;

interface AppState extends Data {
  loaded: boolean;
  projects: string[];
  bots: Bot[];
  settings: Settings;
  /** What each CLI listed; absent while it is being asked. */
  catalogs: Partial<Record<Family, Catalog>>;
  loadModels: (family: Family, refresh?: boolean) => void;
  /** Diff comments not sent yet, by agent. */
  reviews: Record<string, Comment[]>;
  /** Writes, replaces or (with blank text) removes the comment of a line. */
  comment: (id: string, comment: Comment) => void;
  /** What is being written and not yet seen in each agent's chat. */
  chats: Record<string, ChatBox>;
  editChat: (id: string, change: (box: ChatBox) => Partial<ChatBox>) => void;
  view: View;
  modal: Modal;
  /** The context menu being shown, and where. */
  menu: { x: number; y: number; items: MenuItem[] } | null;
  /** A question to confirm before something that can't be undone. */
  ask: { title: string; hint?: string; action: string; run: () => void } | null;
  /** The project being renamed. */
  renaming: string | null;
  filter: string | null;
  toasts: Toast[];
  apply: (event: HubEvent) => void;
  open: (view: View) => void;
  jumpOldest: () => void;
  /** Starts a shell at the project's root and shows it. */
  openTerminal: (project: string) => Promise<void>;
  closeTerminal: (id: string) => Promise<void>;
  refresh: () => Promise<void>;
  reloadBots: () => Promise<void>;
  resume: (id: string) => Promise<void>;
  toast: (toast: Omit<Toast, "id">) => void;
  dismiss: (id: number) => void;
  fail: (error: unknown, title?: string) => void;
}

const DEFAULT_SETTINGS: Settings = {
  language: "auto",
  default_agent: "claude",
  claude: { model: null, effort: null },
  codex: { model: null, effort: null },
  notifications: { needs_you: true, done: false },
  shortcuts: {},
  worktrees_dir: null,
  editor: { open_command: null, server_path: null },
  cheap_explore: true,
  project_names: {},
  prices: {},
  auto_fix: { enabled: false, minutes: 3 },
  workers: { waiting_minutes: 10, quiet_minutes: 30, claude: { model: "sonnet", effort: null }, codex: { model: null, effort: "medium" } },
  saving: { enabled: false, claude: { model: "haiku", effort: "low" }, codex: { model: "gpt-6-luna", effort: "low" }, max_thread_messages: 10, max_live_agents: 4, brief: true },
};

/** The screen of a terminal that is gone gives way to the board. */
const standing = (view: View, terminals: ProjectTerminal[]): View =>
  view.name === "terminal" && !terminals.some((t) => t.id === view.id) ? { name: "board" } : view;

let nextToast = 1;
const asking = new Set<Family>();

export const useApp = create<AppState>((set, get) => ({
  agents: {},
  messages: [],
  usage: [],
  terminals: [],
  loaded: false,
  projects: [],
  bots: [],
  settings: DEFAULT_SETTINGS,
  catalogs: {},
  loadModels: (family, refresh = false) => {
    // A list the CLI gave is kept; a fallback is asked about again.
    if (asking.has(family) || (!refresh && get().catalogs[family]?.source === "cli")) return;
    asking.add(family);
    const put = (catalog: Catalog | undefined) => set((s) => ({ catalogs: { ...s.catalogs, [family]: catalog } }));
    if (refresh) put(undefined);
    api
      .models(family, refresh)
      .catch((e): Catalog => ({ models: [], default_efforts: [], source: "missing", problem: String(e) }))
      .then(put)
      .finally(() => asking.delete(family));
  },
  reviews: {},
  comment: (id, comment) =>
    set((s) => {
      const others = (s.reviews[id] ?? []).filter((c) => !sameLine(c, comment));
      return { reviews: { ...s.reviews, [id]: comment.text.trim() ? [...others, comment] : others } };
    }),
  chats: {},
  editChat: (id, change) =>
    set((s) => {
      const box = s.chats[id] ?? EMPTY_BOX;
      return { chats: { ...s.chats, [id]: { ...box, ...change(box) } } };
    }),
  view: { name: "board" },
  modal: null,
  menu: null,
  ask: null,
  renaming: null,
  filter: null,
  toasts: [],
  apply: (event) =>
    set((s) => {
      if (event.type === "settings") return { settings: event.settings };
      const data = reduce(s, event);
      return { ...data, view: standing(s.view, data.terminals) };
    }),
  open: (view) => {
    // Leaving a finished agent counts as "seen".
    const left = agentLeft(get().view, view);
    if (left) void api.markSeen(left);
    set({ view, modal: null, menu: null });
  },
  jumpOldest: () => {
    const next = longestWaiting(Object.values(get().agents));
    if (next) get().open({ name: "agent", id: next.id });
    else get().toast({ text: t().app.nobodyWaiting });
  },
  openTerminal: (project) =>
    api
      .openTerminal(project)
      .then((terminal) => {
        // The answer may come before the event.
        get().apply({ type: "terminal_opened", terminal });
        get().open({ name: "terminal", id: terminal.id });
      })
      .catch((e) => get().fail(e, t().terminal.openFailed)),
  closeTerminal: (id) => api.closeTerminal(id).catch((e) => get().fail(e, t().terminal.closeFailed)),
  refresh: async () => {
    const [agents, messages, projects, bots, settings, usage, terminals] = await Promise.all([
      api.agents(),
      api.messages(),
      api.projects(),
      api.bots(),
      api.settings(),
      // A daemon from before the update doesn't know these methods.
      api.usage().catch(() => []),
      api.terminals().catch(() => []),
    ]);
    set((s) => ({
      agents: Object.fromEntries(agents.map((a) => [a.id, a])),
      messages,
      projects,
      bots,
      settings,
      usage,
      terminals,
      view: standing(s.view, terminals),
      loaded: true,
    }));
  },
  reloadBots: async () => set({ bots: await api.bots() }),
  resume: (id) =>
    api
      .resume(id)
      .then((agent) => get().apply({ type: "agent", agent }))
      .catch((e) => get().fail(e, t().app.resumeFailed)),
  toast: (toast) => {
    const id = nextToast++;
    set((s) => ({ toasts: addToast(s.toasts, toast, id) }));
    if (!toast.error) setTimeout(() => get().dismiss(id), 6000);
  },
  dismiss: (id) => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })),
  fail: (error, title = t().app.wentWrong) => get().toast({ text: title, detail: describeError(error), error: true }),
}));

// Subscribed before any component, so what they render already reads the new language.
useApp.subscribe((s, before) => {
  if (s.settings.language !== before.settings.language) setLanguage(s.settings.language);
});
