import { open as pickFolder } from "@tauri-apps/plugin-dialog";
import { Archive, Bot, Building2, ChevronDown, ChevronRight, CircleDollarSign, Clock, Columns3, Plus, Search, Settings, SquareTerminal, Workflow, X } from "lucide-react";
import { useMemo, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { api } from "../lib/ipc";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { bindings } from "../store/shortcuts";
import { columnOf, sessionsOf, nested, terminalsOf } from "../store/board";
import { orchestrations } from "../store/orchestration";
import { LimitChip } from "./LimitChip";
import { Logo } from "./Sprite";
import { UpdateButton } from "./UpdateButton";

/** Picks a folder and registers it as a project. */
import { showMenu } from "./ContextMenu";
import { agentMenu, projectMenu } from "./menus";
import { useProjectName } from "../lib/useProjectName";
export async function addProject(): Promise<string | null> {
  const path = await pickFolder({ directory: true });
  if (!path) return null;
  try {
    const root = await api.addProject(path);
    useApp.setState({ projects: await api.projects() });
    return root;
  } catch (e) {
    useApp.getState().fail(e, texts().sidebar.addProjectFailed);
    return null;
  }
}

export function Sidebar() {
  const t = useT();
  const pname = useProjectName();
  const agents = useApp(useShallow((s) => Object.values(s.agents)));
  const messages = useApp((s) => s.messages);
  const orchestrated = useMemo(() => orchestrations(agents, messages).length, [agents, messages]);
  const terminals = useApp((s) => s.terminals);
  const projects = useApp((s) => s.projects);
  const bots = useApp((s) => s.bots.length);
  const filter = useApp((s) => s.filter);
  const view = useApp((s) => s.view);
  const keys = useApp(useShallow((s) => bindings(s.settings.shortcuts)));
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const { open, jumpOldest, openTerminal, closeTerminal } = useApp.getState();
  const count = (column: string) => agents.filter((a) => columnOf(a.state) === column).length;
  const turns = count("turn");
  const working = count("working");
  const botsWorking = new Set(agents.filter((a) => a.bot && columnOf(a.state) === "working").map((a) => a.bot)).size;

  return (
    <nav aria-label={t.sidebar.navigation} className="side">
      <div className="row" style={{ gap: 10, padding: "0 6px", height: 36, flex: "none" }}>
        <Logo waiting={turns > 0} />
        <span style={{ fontSize: 18, fontWeight: 600, letterSpacing: "-.03em" }}>orpheus</span>
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <button className="btn white" style={{ justifyContent: "space-between", width: "100%" }} onClick={() => useApp.setState({ modal: "new" })}>
          <span className="row"><Plus size={16} />{t.sidebar.newTask}</span>
          <span className="kbd">{keys.new_task}</span>
        </button>
        <button className="btn" style={{ justifyContent: "space-between", width: "100%", color: "var(--muted)" }} onClick={() => useApp.setState({ modal: "palette" })}>
          <span className="row"><Search size={16} />{t.sidebar.search}</span>
          <span className="kbd">{keys.search}</span>
        </button>
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
        <button className={`nav ${view.name === "board" && !filter ? "on" : ""}`} onClick={() => (useApp.setState({ filter: null }), open({ name: "board" }))}>
          <Columns3 size={16} />{t.sidebar.board}<span className="n">{agents.length}</span>
        </button>
        <button className={`nav ${view.name === "orchestration" ? "on" : ""}`} onClick={() => open({ name: "orchestration" })}>
          <Workflow size={16} />{t.sidebar.orchestration}<span className="n">{orchestrated || ""}</span>
        </button>
        <button className="nav" style={{ color: "var(--text)" }} onClick={jumpOldest}>
          <span className="dot turn" style={{ margin: "0 4px" }} />{t.sidebar.yourTurn}<span className="n turn">{turns}</span>
        </button>
        <button className={`nav ${view.name === "bots" ? "on" : ""}`} onClick={() => open({ name: "bots" })}>
          <Bot size={16} />{t.sidebar.bots}<span className="n">{bots}</span>
        </button>
        <button className={`nav ${view.name === "office" ? "on" : ""}`} onClick={() => open({ name: "office" })}>
          <Building2 size={16} />{t.sidebar.office}<span className="n">{botsWorking || ""}</span>
        </button>
        <button className={`nav ${view.name === "archive" ? "on" : ""}`} onClick={() => open({ name: "archive" })}>
          <Archive size={16} />{t.sidebar.archived}
        </button>
        <button className={`nav ${view.name === "automations" ? "on" : ""}`} onClick={() => open({ name: "automations" })}>
          <Clock size={16} />{t.sidebar.automations}
        </button>
        <button className={`nav ${view.name === "spend" ? "on" : ""}`} onClick={() => open({ name: "spend" })}>
          <CircleDollarSign size={16} />{t.sidebar.spend}
        </button>
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
        <span className="grp">{t.sidebar.projects}</span>
        {projects.map((p) => {
          const sessions = sessionsOf(agents, p);
          const shells = terminalsOf(terminals, p);
          const filled = sessions.length > 0 || shells.length > 0;
          const expanded = filled && !collapsed[p];
          return (
            <div key={p}>
              <div className="project" onContextMenu={(e) => showMenu(e, projectMenu(p))}>
                <button
                  title={p}
                  className={`nav ${filter === p ? "on" : ""}`}
                  aria-pressed={filter === p}
                  onClick={() => (open({ name: "board" }), useApp.setState({ filter: filter === p ? null : p }))}
                >
                  <span className="pmark">{pname(p)[0]?.toUpperCase()}</span>
                  <span className="ell">{pname(p)}</span>
                  <span className="n">{sessions.length}</span>
                </button>
                <button className="fold" aria-label={t.menu.newTerminalIn(pname(p))} title={t.menu.newTerminal} onClick={() => void openTerminal(p)}>
                  <SquareTerminal size={14} />
                </button>
                {filled && (
                  <button
                    className="fold"
                    aria-label={t.sidebar.sessionsOf(pname(p))}
                    aria-expanded={expanded}
                    onClick={() => setCollapsed({ ...collapsed, [p]: expanded })}
                  >
                    {expanded ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
                  </button>
                )}
              </div>
              {expanded && (
                <div className="sessions">
                  {nested(sessions).map(({ agent: a, depth }) => {
                    const column = columnOf(a.state);
                    const title = a.title || t.common.untitled;
                    const on = view.name === "agent" && view.id === a.id;
                    return (
                      <button
                        key={a.id}
                        className={`nav ${on ? "on" : ""}`}
                        style={depth ? { paddingLeft: 8 + depth * 14 } : undefined}
                        title={`${title} · ${t.columns[column].title}`}
                        aria-current={on ? "page" : undefined}
                        onClick={() => open({ name: "agent", id: a.id })}
                        onContextMenu={(e) => showMenu(e, agentMenu(a))}
                      >
                        <span className={`dot ${column}`} role="img" aria-label={t.columns[column].title} />
                        <span className="ell">{title}</span>
                      </button>
                    );
                  })}
                  {shells.map((shell) => {
                    const on = view.name === "terminal" && view.id === shell.id;
                    return (
                      <div key={shell.id} className="project">
                        <button
                          className={`nav ${on ? "on" : ""}`}
                          aria-current={on ? "page" : undefined}
                          onClick={() => open({ name: "terminal", id: shell.id })}
                        >
                          <SquareTerminal size={14} />
                          <span className="ell">{shell.name}</span>
                        </button>
                        <button className="fold" aria-label={t.sidebar.closeTerminal(shell.name, pname(p))} title={t.common.close} onClick={() => void closeTerminal(shell.id)}>
                          <X size={14} />
                        </button>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          );
        })}
        <button className="nav" style={{ color: "var(--faint)" }} onClick={() => void addProject()}>
          <Plus size={16} />{t.sidebar.addProject}
        </button>
      </div>
      <button className={`nav ${view.name === "settings" ? "on" : ""}`} style={{ marginTop: "auto", flex: "none" }} onClick={() => open({ name: "settings" })}>
        <Settings size={16} />{t.sidebar.settings}
      </button>
      <UpdateButton />
      <LimitChip />
      <div style={{ marginTop: -12, flex: "none", display: "flex", alignItems: "center", gap: 10, padding: 10, borderRadius: 10, border: "1px solid var(--line)", background: "var(--s1)" }}>
        <span className={`dot ${working > 0 ? "working" : "idle"}`} />
        <span className="muted u-sm">{t.sidebar.workingNow(working)}</span>
      </div>
    </nav>
  );
}
