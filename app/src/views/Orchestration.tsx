import { X } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { showMenu } from "../components/ContextMenu";
import { agentMenu } from "../components/menus";
import { OrchestrationCanvas } from "../components/OrchestrationCanvas";
import { OrchestrationPanel } from "../components/OrchestrationPanel";
import { Filo } from "../components/Sprite";
import { useT } from "../i18n/useT";
import { demoOrchestrations } from "../lib/orchestrationDemo";
import { useProjectName } from "../lib/useProjectName";
import { useApp } from "../store/app";
import { columnOf } from "../store/board";
import { agentsIn, orchestrations } from "../store/orchestration";

export function Orchestration({ selected }: { selected?: string }) {
  const t = useT();
  const pname = useProjectName();
  const agents = useApp((s) => s.agents);
  const messages = useApp((s) => s.messages);
  const loaded = useApp((s) => s.loaded);
  const filter = useApp((s) => s.filter);
  const open = useApp((s) => s.open);

  // The demo keeps its agents, and which one is open, to itself.
  const [demo, setDemo] = useState<ReturnType<typeof demoOrchestrations> | null>(null);
  const [demoOpen, setDemoOpen] = useState<string>();

  const trees = useMemo(() => {
    const all = demo ? orchestrations(demo.agents, demo.messages) : orchestrations(Object.values(agents), messages);
    return filter && !demo ? all.filter((tree) => tree.agent.project === filter) : all;
  }, [demo, agents, messages, filter]);
  const shown = trees.flatMap(agentsIn);
  const id = demo ? demoOpen : selected;
  const agent = id === undefined ? undefined : demo ? demo.agents.find((a) => a.id === id) : agents[id];

  const cards = useRef(new Map<string, HTMLElement>());
  const select = (next: string | undefined) => (demo ? setDemoOpen(next) : open({ name: "orchestration", agent: next }));
  const close = () => {
    const card = id === undefined ? undefined : cards.current.get(id);
    select(undefined);
    if (!card) return;
    card.dataset.still = "";
    card.focus({ preventScroll: true });
    delete card.dataset.still;
  };

  // Archived or removed while it was open.
  const lost = !demo && loaded && id !== undefined && !agent;
  useEffect(() => {
    if (lost) open({ name: "orchestration" });
  }, [lost, open]);

  const latest = useRef({ close, opened: false });
  latest.current = { close, opened: !!agent };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || !latest.current.opened) return;
      // In the terminal and in fields, Esc is theirs; so it is in a dialog or a menu.
      if ((e.target as HTMLElement).matches("input, textarea") || useApp.getState().modal || document.querySelector(".scrim, .pop")) return;
      e.preventDefault();
      e.stopPropagation();
      latest.current.close();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  return (
    <main className="shell">
      <header className="top">
        <h1>{t.sidebar.orchestration}</h1>
        {trees.length > 0 && (
          <span className="meta ell">
            {t.orchestration.summary(trees.length, shown.length, shown.filter((a) => columnOf(a.state) === "turn").length)}
          </span>
        )}
        {filter && !demo && (
          <button className="btn sm" onClick={() => useApp.setState({ filter: null })}>
            <span className="pmark">{pname(filter)[0]?.toUpperCase()}</span>
            {pname(filter)}
            <X size={14} aria-label={t.board.clearFilter} />
          </button>
        )}
        {import.meta.env.DEV && (
          <button className="btn u-push" onClick={() => (setDemoOpen(undefined), setDemo(demo ? null : demoOrchestrations(Date.now())))}>
            {demo ? "Stop demo" : "Demo"}
          </button>
        )}
      </header>
      <div className="canvas-row">
        {trees.length > 0 ? (
          <OrchestrationCanvas
            key={demo ? "demo" : "real"}
            trees={trees}
            selected={agent?.id}
            known={loaded && !demo ? agents : null}
            remember={!demo}
            cards={cards}
            onOpen={select}
            onMenu={(e, a) => !demo && showMenu(e, agentMenu(a))}
          />
        ) : (
          <div style={{ flex: 1, minWidth: 0, display: "flex" }}>
            <div style={{ margin: "auto", padding: 20, display: "flex", flexDirection: "column", alignItems: "center", gap: 14, textAlign: "center", maxWidth: 460 }}>
              <Filo pose="sleep" scale={6} />
              <h2 style={{ fontSize: 20, fontWeight: 600 }}>{t.orchestration.empty}</h2>
              <p className="muted">{t.orchestration.emptyHint}</p>
              <button className="btn white" onClick={() => useApp.setState({ modal: "new" })}>{t.sidebar.newTask}</button>
            </div>
          </div>
        )}
        {agent && <OrchestrationPanel key={agent.id} agent={agent} demo={!!demo} onClose={close} />}
      </div>
    </main>
  );
}
