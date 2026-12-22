// The chat view of a Claude agent: its entries, the messages not seen yet and
// the choice between chat and terminal.

import { t } from "../i18n";
import type { ChatEntry } from "../lib/ipc";
import { insertPaths } from "./board";

export type Result = Extract<ChatEntry, { type: "result" }>;

/** An entry of the conversation; a call gets its result once that is read. */
export type Item = Exclude<ChatEntry, Result> & { result?: Result };

/** Adds what was read, giving each call its result. Unchanged items keep their identity. */
export function append(items: Item[], entries: ChatEntry[]): Item[] {
  if (!entries.length) return items;
  const next = [...items];
  const at = new Map(next.map((item, i) => [item.id, i]));
  for (const entry of entries) {
    const known = at.get(entry.id);
    if (entry.type === "result") {
      if (known !== undefined) next[known] = { ...next[known], result: entry };
    } else if (known === undefined) {
      at.set(entry.id, next.push(entry) - 1);
    }
  }
  return next;
}

/** A message sent and not yet in the transcript. */
export interface Pending {
  id: number;
  text: string;
  /** How many messages of the user there were when it was sent. */
  after: number;
}

export interface ChatBox {
  draft: string;
  /** Paths of the attached files. */
  files: string[];
  pending: Pending[];
}

export const EMPTY_BOX: ChatBox = { draft: "", files: [], pending: [] };

export const userCount = (items: Item[]) => items.filter((i) => i.type === "user").length;

/** The message that is typed: the text, then the paths of the attachments. */
export function composed(draft: string, files: string[]): string {
  const text = draft.trim();
  return files.length ? insertPaths(text, text.length, files).trim() : text;
}

/** Claude Code puts a tag where an image's path was. */
const comparable = (text: string) =>
  text
    .replace(/\[Image #\d+\]/g, " ")
    .replace(/"(?:[^"\\]|\\.)*\.(?:png|jpe?g|gif|webp)"|\S+\.(?:png|jpe?g|gif|webp)\b/gi, " ")
    .replace(/\s+/g, " ")
    .trim();

/**
 * The messages still to be seen. One entry can hold several, as Claude joins
 * what was queued, and each occurrence accounts for one.
 */
export function settle(pending: Pending[], items: Item[]): Pending[] {
  if (!pending.length) return pending;
  const said = items.flatMap((i) => (i.type === "user" ? [i.text] : []));
  const rest = said.map(comparable);
  const left = pending.filter((p) => {
    const text = comparable(p.text);
    for (let i = p.after; i < said.length; i++) {
      // Only images: nothing to compare but their tags.
      if (!text ? said[i].includes("[Image #") : rest[i].includes(text)) {
        rest[i] = rest[i].replace(text, "");
        return false;
      }
    }
    return true;
  });
  return left.length === pending.length ? pending : left;
}

const VERBS: Record<string, keyof ReturnType<typeof t>["verbs"]> = {
  Bash: "ran",
  Read: "read",
  Edit: "edited",
  MultiEdit: "edited",
  NotebookEdit: "edited",
  Write: "wrote",
  Grep: "searched",
  Glob: "searched",
  WebSearch: "searched",
  WebFetch: "fetched",
  AskUserQuestion: "asked",
  ExitPlanMode: "planned",
};

/** How a call is named in its line; an MCP tool by its server and name. */
export const verb = (name: string) => (VERBS[name] && t().verbs[VERBS[name]]) ?? name.replace(/^mcp__/, "").replaceAll("__", " · ");

/** A path inside the task's folder is shown from there. */
export const relative = (path: string, cwd: string) => (path.startsWith(`${cwd}/`) ? path.slice(cwd.length + 1) : path);

export const duration = (seconds: number) => `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;

export type Mode = "chat" | "terminal";

const KEY = "agent-mode";

export const parseMode = (stored: string | null): Mode => (stored === "chat" ? "chat" : "terminal");

export function loadMode(): Mode {
  try {
    return parseMode(localStorage.getItem(KEY));
  } catch {
    return "terminal";
  }
}

export function saveMode(mode: Mode): void {
  try {
    localStorage.setItem(KEY, mode);
  } catch {
    // Only a convenience.
  }
}
