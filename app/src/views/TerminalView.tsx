import type { Terminal as XTerm } from "@xterm/xterm";
import { ArrowLeft, SquareTerminal } from "lucide-react";
import { useRef } from "react";
import { Terminal } from "../components/Terminal";
import { useApp } from "../store/app";
import { baseName } from "../store/board";

/** A project's shell: nothing but the terminal. */
export function TerminalView({ id }: { id: string }) {
  const terminal = useApp((s) => s.terminals.find((t) => t.id === id));
  const modal = useApp((s) => s.modal);
  const term = useRef<XTerm>(null);
  const { open, closeTerminal, apply } = useApp.getState();
  if (!terminal) return null;

  return (
    <main className="shell">
      <header className="top">
        <button className="btn" aria-label="Back to the board" style={{ width: 32, padding: 0, justifyContent: "center" }} onClick={() => open({ name: "board" })}>
          <ArrowLeft size={16} />
        </button>
        <SquareTerminal size={20} color="var(--muted)" style={{ flex: "none" }} />
        <div style={{ minWidth: 0, display: "flex", flexDirection: "column" }}>
          <h1 className="ell" style={{ fontSize: 16, lineHeight: 1.3 }}>{terminal.name}</h1>
          <span className="meta ell" title={terminal.project}>{baseName(terminal.project)} · {terminal.project}</span>
        </div>
        <button className="btn sm ghost" style={{ marginLeft: "auto" }} onClick={() => closeTerminal(id)}>Close</button>
      </header>
      {/* A shell that ended before it could be shown is not announced again. */}
      <Terminal id={id} handle={term} agentKeys={false} hidden={!!modal} drops={!modal} onGone={() => apply({ type: "terminal_closed", id })} />
    </main>
  );
}
