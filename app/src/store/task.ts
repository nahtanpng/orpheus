// Rules of the new task dialog, without React so they can be tested.
import type { Branches, IssueRef } from "../lib/ipc";
import { slugify } from "./board";

/** The branch a new task gets unless another name is typed; empty when the core names it from the task. */
export function proposedBranch(prompt: string, issue: IssueRef | undefined, shell: boolean): string {
  const title = prompt.trim().split("\n")[0];
  if (shell) return "terminal";
  return issue ? `issue-${issue.number}-${slugify(title.replace(`#${issue.number} `, ""))}` : "";
}

export interface BaseRow {
  name: string;
  note: "default" | "checked out" | "";
}

/**
 * The branches to start from: the main one, the checked out one, then the rest.
 * Older ones are apart, except the one already picked.
 */
export function baseRows(branches: Branches, query: string, picked: string) {
  const q = query.trim().toLowerCase();
  const rank = (b: string) => (b === branches.default ? 0 : b === branches.current ? 1 : 2);
  const rows = branches.all
    .filter((b) => b.toLowerCase().includes(q))
    .sort((a, b) => rank(a) - rank(b))
    .map((name): BaseRow => ({ name, note: name === branches.default ? "default" : name === branches.current ? "checked out" : "" }));
  const older = new Set(branches.older);
  const apart = (row: BaseRow) => older.has(row.name) && row.name !== picked;
  return { top: rows.filter((r) => !apart(r)), older: rows.filter(apart) };
}
