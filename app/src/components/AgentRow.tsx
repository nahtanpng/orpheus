import type { Agent } from "../lib/ipc";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { columnOf, elapsed, estimate, totalTokens } from "../store/board";

export const runnerName = (a: Agent) => [a.bot ?? a.kind, a.model, a.effort].filter(Boolean).join(" · ");

/** One agent inside a card or a list: state, name, changes, spend and time. */
export function AgentRow({ agent, label, now }: { agent: Agent; label?: string; now: number }) {
  const t = useT();
  const open = useApp((s) => s.open);
  const state = columnOf(agent.state);
  const name = label ?? runnerName(agent);
  const spent = totalTokens(agent.total.tokens) > 0 ? estimate(agent.total) : "";
  // A title needs the width, so spend and time move to the tooltip.
  const details = label ? ` · ${[spent, elapsed(agent.state_since, now)].filter(Boolean).join(" · ")}` : "";
  return (
    <button className="nav lift" style={{ padding: "0 4px", flex: "none" }} title={`${name} · ${t.columns[state].title}${details}`} onClick={() => open({ name: "agent", id: agent.id })}>
      <span className={`dot ${state}`} role="img" aria-label={t.columns[state].title} />
      <span className="mono ell" style={{ fontSize: 12 }}>{name}</span>
      <span className="n" style={{ whiteSpace: "nowrap" }}>
        {agent.report && (agent.report.outcome === "failed" ? "✗ " : "✓ ")}
        {(agent.added > 0 || agent.removed > 0) && (
          <>
            <span style={{ color: "var(--done)" }}>+{agent.added}</span> <span style={{ color: "var(--del)" }}>−{agent.removed}</span>{" "}
          </>
        )}
        {!label && `${spent} ${elapsed(agent.state_since, now)}`}
      </span>
    </button>
  );
}
