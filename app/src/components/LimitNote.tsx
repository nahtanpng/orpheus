import type { Agent } from "../lib/ipc";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { limitNote } from "../store/board";

/** Says on a card when the plan of a stopped agent has its limit back. */
export function LimitNote({ agents, now }: { agents: Agent[]; now: number }) {
  useT();
  const usage = useApp((s) => s.usage);
  const notes = new Set(agents.map((a) => limitNote(a, usage, now)));
  return [...notes].map((note) => note && <span key={note} className="err">{note}</span>);
}
