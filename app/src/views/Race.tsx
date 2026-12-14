import { ArrowLeft } from "lucide-react";
import { useEffect, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { DiffView } from "../components/DiffView";
import { runnerName } from "../components/AgentRow";
import { CloseButton, Dialog } from "../components/ui";
import { type Agent, api } from "../lib/ipc";
import { useApp } from "../store/app";
import { columnOf, compact, elapsed, estimate, runnersOf, STATE_NAMES, totalTokens } from "../store/board";

/** Compares the runners of a race and keeps one. */
export function RaceView({ race }: { race: string }) {
  const runners = useApp(useShallow((s) => runnersOf(Object.values(s.agents), race)));
  const { open, fail, toast } = useApp.getState();
  const [selected, setSelected] = useState<string>();
  const [picking, setPicking] = useState<Agent>();
  const [busy, setBusy] = useState(false);
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 5000);
    return () => clearInterval(timer);
  }, []);
  const shown = runners.find((a) => a.id === selected) ?? runners[0];

  const pick = async (winner: Agent) => {
    setBusy(true);
    try {
      await api.pickRace(winner.id);
      toast({ text: `Kept ${runnerName(winner)}. The other runners were discarded.` });
      open({ name: "agent", id: winner.id, tab: "diff" });
    } catch (e) {
      fail(e, "Could not discard the other runners");
      setBusy(false);
      setPicking(undefined);
    }
  };

  return (
    <main className="shell">
      <header className="top">
        <button className="btn" aria-label="Back to the board" style={{ width: 32, padding: 0, justifyContent: "center" }} onClick={() => open({ name: "board" })}>
          <ArrowLeft size={16} />
        </button>
        <h1 className="ell" style={{ fontSize: 16 }}>{shown?.title ?? "Race"}</h1>
      </header>
      {!shown ? (
        <p className="meta" style={{ padding: 20 }}>this race is over</p>
      ) : (
        <>
          <div style={{ flex: "none", display: "flex", gap: 10, padding: 12, overflowX: "auto", borderBottom: "1px solid var(--line)" }}>
            {runners.map((a) => (
              <div key={a.id} className={`botcard ${a.id === shown.id ? "on" : ""}`} style={{ flex: "1 0 240px", flexDirection: "column", alignItems: "stretch", gap: 6, borderStyle: "solid", borderWidth: 1 }}>
                <div className="row">
                  <span className={`dot ${columnOf(a.state)}`} />
                  <span className="mono ell" style={{ fontSize: 13, fontWeight: 500 }}>{runnerName(a)}</span>
                  <span className="meta" style={{ marginLeft: "auto", whiteSpace: "nowrap" }}>{STATE_NAMES[columnOf(a.state)]} · {elapsed(a.state_since, now)}</span>
                </div>
                <span className="meta">
                  <span style={{ color: "var(--done)" }}>+{a.added}</span> <span style={{ color: "var(--del)" }}>−{a.removed}</span>
                  <Files agent={a} />
                  {totalTokens(a.total.tokens) > 0 && ` · ${compact(totalTokens(a.total.tokens))} tokens · ${estimate(a.total)}`}
                </span>
                <span className="clamp muted" style={{ fontSize: 13, minHeight: 38 }}>{a.last_message}</span>
                <div className="row">
                  <button className="btn sm" aria-pressed={a.id === shown.id} onClick={() => setSelected(a.id)}>View diff</button>
                  <button className="btn sm ghost" onClick={() => open({ name: "agent", id: a.id })}>Open</button>
                  <button className="btn sm white" style={{ marginLeft: "auto" }} disabled={runners.length < 2} onClick={() => setPicking(a)}>Pick this one</button>
                </div>
              </div>
            ))}
          </div>
          <DiffView key={shown.id} id={shown.id} />
        </>
      )}
      {picking && (
        <Dialog label="Pick a runner" width={480} top={160} onClose={() => setPicking(undefined)}>
          <div className="dhead">
            <div style={{ flex: 1 }}>
              <h2>Keep {runnerName(picking)}?</h2>
              <span className="muted" style={{ fontSize: 13 }}>
                The other {runners.length - 1 === 1 ? "runner is" : "runners are"} stopped and archived, and their worktrees removed with any uncommitted changes. This can't be undone. Their branches stay.
              </span>
            </div>
            <CloseButton onClick={() => setPicking(undefined)} />
          </div>
          <div className="dfoot">
            <button className="btn ghost" onClick={() => setPicking(undefined)}>Cancel</button>
            <button className="btn danger solid" disabled={busy} onClick={() => void pick(picking)}>Keep and discard the others</button>
          </div>
        </Dialog>
      )}
    </main>
  );
}

/** How many files the runner changed. */
function Files({ agent }: { agent: Agent }) {
  const [count, setCount] = useState<number>();
  useEffect(() => {
    let stale = false;
    api.diffStats(agent.id).then((f) => !stale && setCount(f.length)).catch(() => {});
    return () => {
      stale = true;
    };
  }, [agent.id, agent.added, agent.removed]);
  return count === undefined ? null : ` · ${count} ${count === 1 ? "file" : "files"}`;
}
