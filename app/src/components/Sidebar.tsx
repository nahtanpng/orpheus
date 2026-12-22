import { open as pickFolder } from "@tauri-apps/plugin-dialog";
import { Archive, Bot, ChevronDown, ChevronRight, CircleDollarSign, Clock, Columns3, Plus, Search, Settings, SquareTerminal, X } from "lucide-react";
import { useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { api } from "../lib/ipc";
import { useApp } from "../store/app";
import { bindings } from "../store/shortcuts";
import { baseName, columnOf, sessionsOf, STATE_NAMES, nested, terminalsOf } from "../store/board";
import { ContextMenu } from "./ContextMenu";
import { LimitChip } from "./LimitChip";
import { Logo } from "./Sprite";
import { UpdateButton } from "./UpdateButton";

/** Picks a folder and registers it as a project. */
export async function addProject(): Promise<string | null> {
  const path = await pickFolder({ directory: true });
  if (!path) return null;
  try {
    const root = await api.addProject(path);
    useApp.setState({ projects: await api.projects() });
    return root;
  } catch (e) {
    useApp.getState().fail(e, "Could not add the project");
    return null;
  }
}

export function Sidebar() {
  const agents = useApp(useShallow((s) => Object.values(s.agents)));
  const terminals = useApp((s) => s.terminals);
  const projects = useApp((s) => s.projects);
  const bots = useApp((s) => s.bots.length);
  const filter = useApp((s) => s.filter);
  const view = useApp((s) => s.view);
  const keys = useApp(useShallow((s) => bindings(s.settings.shortcuts)));
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [menu, setMenu] = useState<{ project: string; x: number; y: number } | null>(null);
  const { open, jumpOldest, openTerminal, closeTerminal } = useApp.getState();
  const count = (column: string) => agents.filter((a) => columnOf(a.state) === column).length;
  const turns = count("turn");
  const working = count("working");

  return (
    <nav aria-label="Navigation" className="side">
      <div className="row" style={{ gap: 10, padding: "0 6px", height: 36, flex: "none" }}>
        <Logo waiting={turns > 0} />
        <span style={{ fontSize: 18, fontWeight: 600, letterSpacing: "-.03em" }}>orpheus</span>
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <button className="btn white" style={{ justifyContent: "space-between", width: "100%" }} onClick={() => useApp.setState({ modal: "new" })}>
          <span className="row"><Plus size={16} />New task</span>
          <span className="kbd">{keys.new_task}</span>
        </button>
        <button className="btn" style={{ justifyContent: "space-between", width: "100%", color: "var(--muted)" }} onClick={() => useApp.setState({ modal: "palette" })}>
          <span className="row"><Search size={16} />Search</span>
          <span className="kbd">{keys.search}</span>
        </button>
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
        <button className={`nav ${view.name === "board" && !filter ? "on" : ""}`} onClick={() => (useApp.setState({ filter: null }), open({ name: "board" }))}>
          <Columns3 size={16} />Board<span className="n">{agents.length}</span>
        </button>
        <button className="nav" style={{ color: "var(--text)" }} onClick={jumpOldest}>
          <span className="dot turn" style={{ margin: "0 4px" }} />Your turn<span className="n turn">{turns}</span>
        </button>
        <button className={`nav ${view.name === "bots" ? "on" : ""}`} onClick={() => open({ name: "bots" })}>
          <Bot size={16} />Bots<span className="n">{bots}</span>
        </button>
        <button className={`nav ${view.name === "archive" ? "on" : ""}`} onClick={() => open({ name: "archive" })}>
          <Archive size={16} />Archived
        </button>
        <button className={`nav ${view.name === "automations" ? "on" : ""}`} onClick={() => open({ name: "automations" })}>
          <Clock size={16} />Automations
        </button>
        <button className={`nav ${view.name === "spend" ? "on" : ""}`} onClick={() => open({ name: "spend" })}>
          <CircleDollarSign size={16} />Spend
        </button>
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
        <span className="grp">Projects</span>
        {projects.map((p) => {
          const sessions = sessionsOf(agents, p);
          const shells = terminalsOf(terminals, p);
          const filled = sessions.length > 0 || shells.length > 0;
          const expanded = filled && !collapsed[p];
          return (
            <div key={p}>
              <div
                className="project"
                onContextMenu={(e) => {
                  e.preventDefault();
                  setMenu({ project: p, x: e.clientX, y: e.clientY });
                }}
                onKeyDown={(e) => {
                  if (e.key !== "ContextMenu" && !(e.key === "F10" && e.shiftKey)) return;
                  e.preventDefault();
                  const at = e.currentTarget.getBoundingClientRect();
                  setMenu({ project: p, x: at.left + 8, y: at.bottom });
                }}
              >
                <button
                  title={p}
                  className={`nav ${filter === p ? "on" : ""}`}
                  aria-pressed={filter === p}
                  onClick={() => (open({ name: "board" }), useApp.setState({ filter: filter === p ? null : p }))}
                >
                  <span className="pmark">{baseName(p)[0]?.toUpperCase()}</span>
                  <span className="ell">{baseName(p)}</span>
                  <span className="n">{sessions.length}</span>
                </button>
                <button className="fold" aria-label={`New terminal in ${baseName(p)}`} title="New terminal" onClick={() => void openTerminal(p)}>
                  <SquareTerminal size={14} />
                </button>
                {filled && (
                  <button
                    className="fold"
                    aria-label={`Sessions of ${baseName(p)}`}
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
                    const title = a.title || "untitled";
                    const on = view.name === "agent" && view.id === a.id;
                    return (
                      <button
                        key={a.id}
                        className={`nav ${on ? "on" : ""}`}
                        style={depth ? { paddingLeft: 8 + depth * 14 } : undefined}
                        title={`${title} · ${STATE_NAMES[column]}`}
                        aria-current={on ? "page" : undefined}
                        onClick={() => open({ name: "agent", id: a.id })}
                      >
                        <span className={`dot ${column}`} role="img" aria-label={STATE_NAMES[column]} />
                        <span className="ell">{title}</span>
                      </button>
                    );
                  })}
                  {shells.map((t) => {
                    const on = view.name === "terminal" && view.id === t.id;
                    return (
                      <div key={t.id} className="project">
                        <button
                          className={`nav ${on ? "on" : ""}`}
                          aria-current={on ? "page" : undefined}
                          onClick={() => open({ name: "terminal", id: t.id })}
                        >
                          <SquareTerminal size={14} />
                          <span className="ell">{t.name}</span>
                        </button>
                        <button className="fold" aria-label={`Close ${t.name} of ${baseName(p)}`} title="Close" onClick={() => void closeTerminal(t.id)}>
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
          <Plus size={16} />Add project
        </button>
      </div>
      <button className={`nav ${view.name === "settings" ? "on" : ""}`} style={{ marginTop: "auto", flex: "none" }} onClick={() => open({ name: "settings" })}>
        <Settings size={16} />Settings
      </button>
      {menu && (
        <ContextMenu
          key={menu.project}
          x={menu.x}
          y={menu.y}
          label={baseName(menu.project)}
          items={[{ label: "New terminal", icon: <SquareTerminal size={14} />, run: () => void openTerminal(menu.project) }]}
          onClose={() => setMenu(null)}
        />
      )}
      <UpdateButton />
      <LimitChip />
      <div style={{ marginTop: -12, flex: "none", display: "flex", alignItems: "center", gap: 10, padding: 10, borderRadius: 10, border: "1px solid var(--line)", background: "var(--s1)" }}>
        <span className={`dot ${working > 0 ? "working" : "idle"}`} />
        <span className="muted" style={{ fontSize: 13 }}>{working} working now</span>
      </div>
    </nav>
  );
}
