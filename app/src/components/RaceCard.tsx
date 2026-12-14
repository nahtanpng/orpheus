import { Flag } from "lucide-react";
import type { Agent } from "../lib/ipc";
import { useApp } from "../store/app";
import { baseName, type ColumnId, columnOf, elapsed, estimate, STATE_NAMES, totalTokens } from "../store/board";

export const runnerName = (a: Agent) => [a.bot ?? a.kind, a.model, a.effort].filter(Boolean).join(" · ");

/** The runners of one race, one row each. */
export function RaceCard({ runners, column, now }: { runners: Agent[]; column: ColumnId; now: number }) {
  const open = useApp((s) => s.open);
  const first = runners[0];
  return (
    <article className={`card ${column === "turn" ? "turn" : ""}`}>
      <div className="row meta">
        <Flag size={12} aria-hidden />
        <span className="ell">race · {baseName(first.project)}</span>
      </div>
      <span className="clamp" style={{ fontSize: 15, fontWeight: 600, lineHeight: 1.3 }}>{first.title || "untitled"}</span>
      <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
        {runners.map((a) => {
          const state = columnOf(a.state);
          return (
            <button key={a.id} className="nav" style={{ padding: "0 4px" }} title={STATE_NAMES[state]} onClick={() => open({ name: "agent", id: a.id })}>
              <span className={`dot ${state}`} role="img" aria-label={STATE_NAMES[state]} />
              <span className="mono ell" style={{ fontSize: 12 }}>{runnerName(a)}</span>
              <span className="n" style={{ whiteSpace: "nowrap" }}>
                {(a.added > 0 || a.removed > 0) && (
                  <>
                    <span style={{ color: "var(--done)" }}>+{a.added}</span> <span style={{ color: "var(--del)" }}>−{a.removed}</span>{" "}
                  </>
                )}
                {totalTokens(a.total.tokens) > 0 && `${estimate(a.total)} `}
                {elapsed(a.state_since, now)}
              </span>
            </button>
          );
        })}
      </div>
      <button className="btn sm" style={{ alignSelf: "flex-start" }} onClick={() => open({ name: "race", id: first.race! })}>
        Compare
      </button>
    </article>
  );
}
