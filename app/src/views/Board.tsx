import { X } from "lucide-react";
import { useEffect, useState } from "react";
import { AgentCard } from "../components/AgentCard";
import { RaceCard } from "../components/RaceCard";
import { Filo } from "../components/Sprite";
import { Dot } from "../components/ui";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { cardsByColumn, COLUMNS, groupByColumn, search } from "../store/board";
import { bindings } from "../store/shortcuts";
import { useProjectName } from "../lib/useProjectName";

export function Board() {
  const t = useT();
  const pname = useProjectName();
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
  const [query, setQuery] = useState("");
  const inProject = all.filter((a) => !filter || a.project === filter);
  const matching = new Set(search(inProject, query).map((a) => a.id));
  const shown = query.trim() ? inProject.filter((a) => matching.has(a.id)) : inProject;
  const columns = cardsByColumn(shown);
  const waiting = groupByColumn(shown).turn.length;
  const summary = all.length
    ? t.board.summary(shown.length, waiting)
    : t.board.noAgents;

  return (
    <main className="shell">
      <header className="top">
        <h1>{t.board.title}</h1>
        <span className="meta ell">{summary}</span>
        {filter && (
          <button className="btn sm" onClick={() => useApp.setState({ filter: null })}>
            <span className="pmark">{pname(filter)[0]?.toUpperCase()}</span>
            {pname(filter)}
            <X size={14} aria-label={t.board.clearFilter} />
          </button>
        )}
        <span style={{ marginLeft: "auto" }} />
        {all.length > 0 && (
          <input
            type="search"
            aria-label={t.board.filterCards}
            className="field"
            style={{ width: 200, height: 30 }}
            placeholder={t.board.filterCards}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && query && (e.stopPropagation(), setQuery(""))}
          />
        )}
        {waiting > 0 && (
          <button className="btn turn" onClick={jumpOldest}>
            {t.board.answerOldest}<span className="kbd">{keys.jump}</span>
          </button>
        )}
      </header>
      <div className="board">
        {COLUMNS.map((id) => (
          <section key={id} aria-label={t.columns[id].title} className="col">
            <div className="colhead">
              <Dot column={id} />
              <span className={`ct-${id}`}>{t.columns[id].title}</span>
              <span className="n">{columns[id].length}</span>
            </div>
            {columns[id].map((group) =>
              group.length > 1 && group[0].race ? (
                <RaceCard key={group[0].race} runners={group} column={id} now={now} />
              ) : (
                <AgentCard key={group[0].id} agent={group[0]} workers={group.slice(1)} now={now} />
              ),
            )}
            {columns[id].length === 0 && (
              <div className="empty">
                {all.length === 0 && id === "working" ? (
                  <>
                    <Filo pose="sleep" scale={3} />
                    <span>{t.board.nothingRunning}</span>
                    <button className="btn white sm" onClick={() => useApp.setState({ modal: "new" })}>
                      {t.board.createFirst}<span className="kbd">{keys.new_task}</span>
                    </button>
                  </>
                ) : (
                  <span>{t.columns[id].empty}</span>
                )}
              </div>
            )}
          </section>
        ))}
      </div>
    </main>
  );
}
