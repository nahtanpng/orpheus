import { X } from "lucide-react";
import { useEffect, useState } from "react";
import { AgentCard } from "../components/AgentCard";
import { RaceCard } from "../components/RaceCard";
import { Filo } from "../components/Sprite";
import { Dot } from "../components/ui";
import { useApp } from "../store/app";
import { baseName, cardsByColumn, COLUMNS, groupByColumn } from "../store/board";
import { bindings } from "../store/shortcuts";

export function Board() {
  const agents = useApp((s) => s.agents);
  const filter = useApp((s) => s.filter);
  const keys = bindings(useApp((s) => s.settings.shortcuts));
  const jumpOldest = useApp((s) => s.jumpOldest);
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 5000);
    return () => clearInterval(timer);
  }, []);

  const all = Object.values(agents);
  const shown = all.filter((a) => !filter || a.project === filter);
  const columns = cardsByColumn(shown);
  const waiting = groupByColumn(shown).turn.length;
  const summary = all.length
    ? `${shown.length} ${shown.length === 1 ? "agent" : "agents"} · ${waiting} waiting for you`
    : "no agents yet";

  return (
    <main className="shell">
      <header className="top">
        <h1>Board</h1>
        <span className="meta ell">{summary}</span>
        {filter && (
          <button className="btn sm" onClick={() => useApp.setState({ filter: null })}>
            <span className="pmark">{baseName(filter)[0]?.toUpperCase()}</span>
            {baseName(filter)}
            <X size={14} aria-label="clear filter" />
          </button>
        )}
        <span style={{ marginLeft: "auto" }} />
        {waiting > 0 && (
          <button className="btn turn" onClick={jumpOldest}>
            Answer the oldest<span className="kbd">{keys.jump}</span>
          </button>
        )}
      </header>
      <div className="board">
        {COLUMNS.map((col) => (
          <section key={col.id} aria-label={col.title} className="col">
            <div className="colhead">
              <Dot column={col.id} />
              <span className={`ct-${col.id}`}>{col.title}</span>
              <span className="n">{columns[col.id].length}</span>
            </div>
            {columns[col.id].map((group) =>
              group.length > 1 && group[0].race ? (
                <RaceCard key={group[0].race} runners={group} column={col.id} now={now} />
              ) : (
                <AgentCard key={group[0].id} agent={group[0]} workers={group.slice(1)} now={now} />
              ),
            )}
            {columns[col.id].length === 0 && (
              <div className="empty">
                {all.length === 0 && col.id === "working" ? (
                  <>
                    <Filo pose="sleep" scale={3} />
                    <span>Nothing running yet. Describe a task and an agent starts on its own branch.</span>
                    <button className="btn white sm" onClick={() => useApp.setState({ modal: "new" })}>
                      Create the first task<span className="kbd">{keys.new_task}</span>
                    </button>
                  </>
                ) : (
                  <span>{col.empty}</span>
                )}
              </div>
            )}
          </section>
        ))}
      </div>
    </main>
  );
}
