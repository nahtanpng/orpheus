import type { Terminal as XTerm } from "@xterm/xterm";
import { Maximize2, MessageSquare, Pause, SquareTerminal, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useT } from "../i18n/useT";
import { type Agent, api } from "../lib/ipc";
import { useMedia } from "../lib/useMedia";
import { useNow } from "../lib/useNow";
import { useProjectName } from "../lib/useProjectName";
import { useApp } from "../store/app";
import { canResume, columnOf, elapsed } from "../store/board";
import type { Mode } from "../store/chat";
import { DEFAULT_WIDTH, loadWidth, saveWidth } from "../store/orchestration";
import { NARROW } from "../store/panel";
import { ChatView } from "../views/ChatView";
import { AgentAvatar } from "./AgentAvatar";
import { Divider } from "./Divider";
import { AgentQuestion } from "./QuestionActions";
import { Terminal } from "./Terminal";
import { Dot } from "./ui";

/** An agent beside the canvas: its conversation, or its terminal. The component must be keyed by the agent. */
export function OrchestrationPanel({ agent, demo, onClose }: {
  agent: Agent;
  /** A made-up agent: there is no screen of its own to open, and nothing takes dropped files. */
  demo: boolean;
  onClose: () => void;
}) {
  const t = useT();
  const pname = useProjectName();
  const now = useNow(5000);
  const { open, resume, fail } = useApp.getState();
  // A dialog on top takes the keys and the files instead.
  const covered = useApp((s) => !!(s.modal || s.ask || s.renaming));
  const floating = useMedia(NARROW);
  const [width, setWidth] = useState(loadWidth);
  const box = useRef<HTMLElement>(null);
  const field = useRef<HTMLTextAreaElement>(null);
  const term = useRef<XTerm>(null);

  const { id, state } = agent;
  const claude = agent.kind === "claude";
  const exited = state === "exited";
  const column = columnOf(state);
  const time = elapsed(agent.state_since, now);
  // Here the choice is not remembered: that one belongs to the agent screen.
  const [mode, setMode] = useState<Mode>(claude ? "chat" : "terminal");
  // The process ended with a previous daemon: only its conversation is left.
  const [gone, setGone] = useState(false);
  useEffect(() => {
    if (!exited) setGone(false);
  }, [exited]);
  const stranded = claude && exited && gone && !!agent.transcript_path;
  const chat = claude && (mode === "chat" || stranded);

  // Neither the chat nor the terminal takes the focus by itself: Esc interrupts the agent
  // there, and right after a click on a card it has to close this instead.
  return (
    <>
      {!floating && (
        <Divider box={box} onResize={setWidth} onSave={saveWidth} onReset={() => (setWidth(DEFAULT_WIDTH), saveWidth(DEFAULT_WIDTH))} />
      )}
      <aside ref={box} aria-label={agent.title || t.common.untitled} className={`agent-panel ${floating ? "floating" : ""}`} style={{ width }}>
        <div className="row" style={{ flex: "none", gap: 10, padding: "10px 12px 0" }}>
          <AgentAvatar agent={agent} />
          <div className="u-grow">
            <h2 className="ell" style={{ fontSize: 15, fontWeight: 600, lineHeight: 1.3 }} title={agent.title}>{agent.title || t.common.untitled}</h2>
            <div className="meta ell">{agent.bot ?? agent.kind} · {pname(agent.project)}{agent.branch && ` · ${agent.branch}`}</div>
          </div>
          <button className="btn sm ghost" style={{ padding: "0 7px" }} aria-label={t.orchestration.fullScreen} title={t.orchestration.fullScreen} disabled={demo} onClick={() => open({ name: "agent", id })}>
            <Maximize2 size={14} />
          </button>
          <button className="btn sm ghost" style={{ padding: "0 7px" }} aria-label={t.common.close} title={`${t.common.close} (Esc)`} onClick={onClose}>
            <X size={15} />
          </button>
        </div>
        <div className="row" style={{ flex: "none", height: 46, padding: "0 12px", borderBottom: "1px solid var(--line)" }}>
          <Dot column={column} />
          <span className={`u-sm ell ct-${column}`}>
            {exited ? t.common.exited(agent.exit_code) : `${t.columns[column].title} · ${column === "turn" ? t.time.ago(time) : time}`}
          </span>
          <span className="u-push" />
          {column === "working" && agent.kind !== "shell" && (
            <button className="btn sm" onClick={() => api.pause(id).catch((e) => fail(e))}><Pause size={14} />{t.agent.pause}</button>
          )}
          {canResume(agent) && <button className="btn sm" onClick={() => void resume(id)}>{t.common.resume}</button>}
          {claude && (
            <div className="switch" role="group" aria-label={t.agent.view}>
              <button aria-pressed={chat} onClick={() => setMode("chat")}><MessageSquare size={13} />{t.agent.chat}</button>
              <button aria-pressed={!chat} disabled={stranded} title={stranded ? t.agent.noTerminalLeft : undefined} onClick={() => setMode("terminal")}>
                <SquareTerminal size={13} />Terminal
              </button>
            </div>
          )}
        </div>
        <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column", position: "relative" }}>
          {chat ? (
            <ChatView
              agent={agent}
              now={now}
              covered={false}
              autoFocus={false}
              drops={!covered && !demo}
              keys={!covered}
              field={field}
              footer={null}
              // The terminal is only attached while it shows: it would take this panel's size.
              screen={() => ""}
              onTerminal={() => setMode("terminal")}
              onDiff={() => !demo && open({ name: "agent", id, tab: "diff" })}
            />
          ) : (
            <>
              {/* A resumed agent has a new terminal: the key attaches again. */}
              <Terminal key={exited ? "exited" : "live"} id={id} handle={term} agentKeys={agent.kind !== "shell"} hidden={covered} autoFocus={false} drops={!covered && !exited && !demo} onGone={() => setGone(true)} />
              {!exited && agent.kind !== "shell" && agent.question && (
                <div className="composer">
                  <AgentQuestion key={agent.question.id} agent={agent} keys={!covered} />
                </div>
              )}
            </>
          )}
        </div>
      </aside>
    </>
  );
}
