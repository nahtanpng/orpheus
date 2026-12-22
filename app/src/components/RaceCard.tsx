import { Flag } from "lucide-react";
import type { Agent } from "../lib/ipc";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { type ColumnId } from "../store/board";
import { AgentRow } from "./AgentRow";
import { LimitNote } from "./LimitNote";
import { useProjectName } from "../lib/useProjectName";

/** The runners of one race, one row each. */
export function RaceCard({ runners, column, now }: { runners: Agent[]; column: ColumnId; now: number }) {
  const t = useT();
  const pname = useProjectName();
  const open = useApp((s) => s.open);
  const first = runners[0];
  return (
    <article className={`card ${column === "turn" ? "turn" : ""}`}>
      <div className="row meta">
        <Flag size={12} aria-hidden />
        <span className="ell">{t.card.race} · {pname(first.project)}</span>
      </div>
      <span className="clamp" style={{ fontSize: 15, fontWeight: 600, lineHeight: 1.3 }}>{first.title || t.common.untitled}</span>
      <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
        {runners.map((a) => <AgentRow key={a.id} agent={a} now={now} />)}
      </div>
      <LimitNote agents={runners} now={now} />
      <button className="btn sm" style={{ alignSelf: "flex-start" }} onClick={() => open({ name: "race", id: first.race! })}>
        {t.card.compare}
      </button>
    </article>
  );
}
