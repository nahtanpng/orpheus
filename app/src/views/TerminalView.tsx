import type { Terminal as XTerm } from "@xterm/xterm";
import { ArrowLeft, SquareTerminal } from "lucide-react";
import { useRef } from "react";
import { Terminal } from "../components/Terminal";
import { useT } from "../i18n/useT";
import { useProjectName } from "../lib/useProjectName";
import { useApp } from "../store/app";

/** A project's shell: nothing but the terminal. */
export function TerminalView({ id }: { id: string }) {
  const t = useT();
  const pname = useProjectName();
  const terminal = useApp((s) => s.terminals.find((shell) => shell.id === id));
  const modal = useApp((s) => s.modal);
  const term = useRef<XTerm>(null);
  const { open, closeTerminal, apply } = useApp.getState();
  if (!terminal) return null;

  return (
    <main className="shell">
      <header className="top">
        <button className="btn" aria-label={t.agent.backToBoard} style={{ width: 32, padding: 0, justifyContent: "center" }} onClick={() => open({ name: "board" })}>
          <ArrowLeft size={16} />
        </button>
        <SquareTerminal size={20} color="var(--muted)" style={{ flex: "none" }} />
        <div style={{ minWidth: 0, display: "flex", flexDirection: "column" }}>
          <h1 className="ell" style={{ fontSize: 16, lineHeight: 1.3 }}>{terminal.name}</h1>
          <span className="meta ell" title={terminal.project}>{pname(terminal.project)} · {terminal.project}</span>
        </div>
        <button className="btn sm ghost" style={{ marginLeft: "auto" }} onClick={() => closeTerminal(id)}>{t.common.close}</button>
      </header>
      {/* A shell that ended before it could be shown is not announced again. */}
      <Terminal id={id} handle={term} agentKeys={false} hidden={!!modal} drops={!modal} onGone={() => apply({ type: "terminal_closed", id })} />
    </main>
  );
}
