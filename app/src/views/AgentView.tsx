import type { Terminal as XTerm } from "@xterm/xterm";
import { ArrowLeft, MessageSquare, PanelRight, Pause, SquareTerminal } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { AgentPanel, Changes } from "../components/AgentPanel";
import { MergeDialog } from "../components/MergeDialog";
import { PullRequestDialog } from "../components/PullRequestDialog";
import { AgentQuestion } from "../components/QuestionActions";
import { Avatar } from "../components/Sprite";
import { Terminal } from "../components/Terminal";
import { CloseButton, Dialog } from "../components/ui";
import { type Agent, api } from "../lib/ipc";
import { useMedia } from "../lib/useMedia";
import { useApp } from "../store/app";
import { loadMode, type Mode, saveMode } from "../store/chat";
import { baseName, canResume, columnOf, elapsed, STATE_NAMES } from "../store/board";
import { loadPrefs, NARROW, type PanelTab, savePrefs, tabsOf } from "../store/panel";
import { actionFor, bindings } from "../store/shortcuts";
import { ChatView } from "./ChatView";

const CHIP = {
  turn: { background: "var(--turn-soft)", color: "var(--turn)" },
  done: { background: "var(--done-soft)", color: "var(--done)" },
  working: { background: "var(--s3)", color: "var(--text)" },
  idle: { background: "var(--s3)", color: "var(--muted)" },
};

export function AgentView({ id, initialTab }: { id: string; initialTab?: "diff" }) {
  const agent = useApp((s) => s.agents[id]);
  const rivals = useApp((s) => Object.values(s.agents).filter((a) => a.id !== id && a.race && a.race === s.agents[id]?.race).length);
  const combo = useApp(useShallow((s) => bindings(s.settings.shortcuts))).toggle_panel;
  const { open, fail } = useApp.getState();

  const narrow = useMedia(NARROW);
  const [tab, setTab] = useState<PanelTab>(initialTab ?? "info");
  // Beside the terminal the choice is remembered; over it, it starts closed.
  const [docked, setDocked] = useState(() => !!initialTab || loadPrefs().open);
  const [floated, setFloated] = useState(!!initialTab);
  const [expanded, setExpanded] = useState(false);
  const shown = narrow ? floated : docked;
  const show = (next: boolean) => {
    if (!next) setExpanded(false);
    if (narrow) setFloated(next);
    else {
      setDocked(next);
      savePrefs({ open: next });
    }
  };

  const tabs = agent ? tabsOf(agent) : [];
  const current = tabs.includes(tab) ? tab : "info";
  const wide = shown && expanded && current === "diff";
  // Part or all of the terminal is behind the panel.
  const covered = wide || (shown && narrow);

  const [preferred, setPreferred] = useState(loadMode);
  // Set when there is no terminal left to show; it is not the user's choice.
  const [gone, setGone] = useState(false);
  const [forced, setForced] = useState(false);
  const claude = agent?.kind === "claude";
  const stranded = gone && agent?.state === "exited" && !!agent.transcript_path;
  const mode: Mode = claude && (stranded || forced) ? "chat" : claude ? preferred : "terminal";
  const chat = mode === "chat";
  const choose = (next: Mode) => {
    setForced(false);
    setPreferred(next);
    saveMode(next);
  };
  useEffect(() => {
    if (stranded) setForced(true);
    else if (agent?.state !== "exited") setGone(false);
  }, [stranded, agent?.state]);

  const term = useRef<XTerm>(null);
  const composer = useRef<HTMLTextAreaElement>(null);
  const panel = useRef<HTMLElement>(null);
  const wasCovered = useRef(false);
  const focusInput = () => (chat ? composer.current : term.current)?.focus();
  useEffect(() => {
    // Keys follow what is on top, so that Esc closes it.
    if (covered) panel.current?.focus();
    else if (wasCovered.current) focusInput();
    wasCovered.current = covered;
  }, [covered]);
  const wasChat = useRef(chat);
  useEffect(() => {
    if (wasChat.current && !chat && !covered) term.current?.focus();
    wasChat.current = chat;
  }, [chat]);

  const latest = useRef({ shown, wide, show });
  latest.current = { shown, wide, show };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      const { modal, settings } = useApp.getState();
      if (target.dataset.recording !== undefined || modal || document.querySelector(".scrim, .menu")) return;
      const { shown, wide, show } = latest.current;
      if (actionFor(e, settings.shortcuts) === "toggle_panel") show(!shown);
      // In the terminal and in fields, Esc is theirs.
      else if (e.key === "Escape" && !target.matches("textarea, input:not([type=checkbox])") && panel.current?.hasAttribute("data-esc")) {
        if (wide) setExpanded(false);
        else show(false);
      } else return;
      e.preventDefault();
      e.stopImmediatePropagation();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  // A new question must not wait behind the expanded diff.
  useEffect(() => {
    if (agent?.question) setExpanded(false);
  }, [agent?.question?.id]);

  const [merging, setMerging] = useState(false);
  const [proposing, setProposing] = useState(false);
  const [prUrl, setPrUrl] = useState<string | null>(null);
  // A dialog on top takes the files instead.
  const modal = useApp((s) => s.modal);
  // Only asks `gh` when the banner that shows the answer is on screen.
  const reviewing = shown && current === "diff" && !!agent?.worktree && (agent.added > 0 || agent.removed > 0);
  useEffect(() => {
    if (!reviewing) return;
    let stale = false;
    api.mergePlan(id).then((p) => !stale && setPrUrl(p.pr_url)).catch(() => {});
    return () => {
      stale = true;
    };
  }, [id, reviewing]);
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 5000);
    return () => clearInterval(timer);
  }, []);
  useEffect(() => {
    if (!initialTab) return;
    setTab(initialTab);
    setDocked(true);
    setFloated(true);
  }, [initialTab]);

  if (!agent) return <main className="shell"><p className="meta" style={{ padding: 20 }}>agent archived</p></main>;
  const column = columnOf(agent.state);
  const exited = agent.state === "exited";
  const shell = agent.kind === "shell";
  const time = elapsed(agent.state_since, now);
  const who = agent.bot ?? agent.kind;

  const requestChanges = () => {
    if (narrow) show(false);
    else setExpanded(false);
    // Once the panel is out of the way.
    requestAnimationFrame(focusInput);
  };
  const screen = () => (term.current ? lastLines(term.current, 8) : "");
  const toTerminal = () => choose("terminal");
  const showDiff = () => {
    setTab("diff");
    show(true);
  };

  return (
    <main className="shell">
      <header className="top">
        <button className="btn" aria-label="Back to the board" style={{ width: 32, padding: 0, justifyContent: "center" }} onClick={() => open({ name: "board" })}>
          <ArrowLeft size={16} />
        </button>
        <Avatar bot={agent.bot} />
        <div style={{ minWidth: 0, display: "flex", flexDirection: "column" }}>
          <h1 className="ell" style={{ fontSize: 16, lineHeight: 1.3 }}>{agent.title || "untitled"}</h1>
          <span className="meta ell">{who} · {baseName(agent.project)}{agent.branch && ` · ${agent.branch}`}{agent.saving && " · saving tokens"}</span>
        </div>
        <span style={{ marginLeft: "auto" }} />
        {claude && (
          <div className="switch" role="group" aria-label="View">
            <button aria-pressed={chat} aria-label="Chat" onClick={() => choose("chat")}>
              <MessageSquare size={13} />
              {!narrow && "Chat"}
            </button>
            <button aria-pressed={!chat} aria-label="Terminal" disabled={stranded} title={stranded ? "Nothing is left of the terminal" : undefined} onClick={toTerminal}>
              <SquareTerminal size={13} />
              {!narrow && "Terminal"}
            </button>
          </div>
        )}
        <span className="row" style={{ gap: 6, flex: "none", height: 26, padding: "0 10px", borderRadius: 99, fontWeight: 600, fontSize: 13, whiteSpace: "nowrap", ...CHIP[column] }}>
          <span className={`dot ${column}`} />
          {/* Beside the switch of a narrow window the colour and the dot say the state. */}
          {exited ? `Exited (code ${agent.exit_code ?? "?"})` : narrow && claude ? time : `${STATE_NAMES[column]} · ${column === "turn" && time !== "now" ? `${time} ago` : time}`}
        </span>
        {agent.race && rivals > 0 && (
          <button className="btn sm" onClick={() => open({ name: "race", id: agent.race! })}>Compare {rivals + 1} runners</button>
        )}
        {/* A narrow chat has its own Stop, by the composer. */}
        {column === "working" && !shell && !(narrow && chat) && (
          <button className="btn sm" onClick={() => api.pause(id).catch((e) => fail(e))}><Pause size={14} />Pause</button>
        )}
        {!exited && <button className="btn sm ghost" onClick={() => void api.kill(id)}>Stop</button>}
        <button className={`btn sm ${shown ? "pressed" : ""}`} aria-label="Sidebar" aria-pressed={shown} title={`${shown ? "Hide" : "Show"} the sidebar (${combo})`} onClick={() => show(!shown)}>
          <PanelRight size={15} />
          {!shown && <Changes agent={agent} />}
          {!shown && !narrow && <span className="kbd">{combo}</span>}
        </button>
      </header>
      <div style={{ flex: 1, minHeight: 0, display: "flex", position: "relative" }}>
        <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", position: "relative" }} inert={wide}>
          {/* It stays under the chat: the same session, at the same size. */}
          <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }} inert={chat}>
            {/* A resumed agent has a new terminal: the key attaches again. */}
            <Terminal key={exited ? "exited" : "live"} id={id} handle={term} agentKeys={!shell} hidden={covered || chat} drops={!chat && !exited && !modal && !merging && !proposing && !wide} onGone={() => setGone(true)} />
            {exited ? (
              // The chat shows its own: never two of them.
              !chat && <Ended agent={agent} />
            ) : (
              !shell && !chat && agent.question && (
                <div className="composer">
                  <AgentQuestion key={agent.question.id} agent={agent} keys={!covered} />
                </div>
              )
            )}
          </div>
          {chat && (
            <ChatView
              key={id}
              agent={agent}
              now={now}
              covered={covered}
              drops={!modal && !merging && !proposing && !covered}
              keys={!covered}
              field={composer}
              footer={exited && <Ended agent={agent} />}
              screen={screen}
              onTerminal={toTerminal}
              onDiff={showDiff}
            />
          )}
        </div>
        {shown && (
          <AgentPanel
            agent={agent}
            box={panel}
            tabs={tabs}
            tab={current}
            onTab={(next) => {
              setTab(next);
              if (next !== "diff") setExpanded(false);
            }}
            floating={narrow}
            expanded={wide}
            onExpand={setExpanded}
            prUrl={prUrl}
            onRequestChanges={requestChanges}
            onPropose={() => setProposing(true)}
            onMerge={() => setMerging(true)}
          />
        )}
      </div>
      {merging && <MergeDialog agent={agent} onClose={() => setMerging(false)} />}
      {proposing && <PullRequestDialog agent={agent} onClose={() => setProposing(false)} onOpened={setPrUrl} />}
    </main>
  );
}

/** What the terminal shows now, as plain text. */
function lastLines(term: XTerm, count: number): string {
  const buffer = term.buffer.active;
  const lines: string[] = [];
  for (let y = buffer.baseY + term.rows - 1; y >= 0 && lines.length < count; y--) {
    const line = buffer.getLine(y)?.translateToString(true) ?? "";
    if (line.trim()) lines.unshift(line);
  }
  return lines.join("\n");
}

/** Footer of an exited agent: archive, with or without the worktree. */
function Ended({ agent }: { agent: Agent }) {
  const { open, fail, toast } = useApp.getState();
  const [dirty, setDirty] = useState<string[]>([]);
  const [confirming, setConfirming] = useState(false);
  const [refused, setRefused] = useState("");
  useEffect(() => {
    api.uncommitted(agent.id).then(setDirty).catch(() => setDirty([]));
  }, [agent.id]);

  const archive = (removeWorktree: boolean, force = false) =>
    api
      .archive(agent.id, removeWorktree, force)
      .then(() => {
        open({ name: "board" });
        toast({
          text: removeWorktree ? "Agent archived and worktree removed." : "Agent archived.",
          undo: removeWorktree ? undefined : () => void api.unarchive(agent.id).catch((e) => fail(e)),
        });
      })
      .catch((e) => (String(e).includes("the archive command") ? setRefused(String(e)) : fail(e, "Could not archive")));

  return (
    <div className="composer" style={{ flexDirection: "row", alignItems: "center", flexWrap: "wrap" }}>
      <div style={{ marginRight: "auto", fontSize: 13, flex: "1 1 220px" }}>
        <span className="muted">The process has ended. The branch and files stay on disk.</span>{" "}
        {dirty.length > 0 && <span className="err">{dirty.length} uncommitted files.</span>}
      </div>
      {canResume(agent) && (
        <button className="btn white" onClick={() => void useApp.getState().resume(agent.id)}>Resume</button>
      )}
      <button className="btn" onClick={() => archive(false)}>Archive</button>
      {agent.worktree && (
        <button className="btn danger" onClick={() => (dirty.length ? setConfirming(true) : archive(true))}>
          Archive and remove worktree
        </button>
      )}
      {refused && (
        <Dialog label="Remove worktree" width={480} top={160} onClose={() => setRefused("")}>
          <div className="dhead">
            <div style={{ flex: 1 }}>
              <h2>Remove it anyway?</h2>
              <span className="muted" style={{ fontSize: 13 }}>Uncommitted changes would be lost. The branch stays.</span>
            </div>
            <CloseButton onClick={() => setRefused("")} />
          </div>
          <div className="dbody"><span className="err" style={{ whiteSpace: "pre-wrap" }}>{refused}</span></div>
          <div className="dfoot">
            <button className="btn ghost" onClick={() => setRefused("")}>Cancel</button>
            <button className="btn danger solid" onClick={() => archive(true, true)}>Remove anyway</button>
          </div>
        </Dialog>
      )}
      {confirming && (
        <Dialog label="Remove worktree" width={480} top={160} onClose={() => setConfirming(false)}>
          <div className="dhead">
            <div style={{ flex: 1 }}>
              <h2>Discard the uncommitted changes?</h2>
              <span className="muted" style={{ fontSize: 13 }}>This can't be undone. The branch stays.</span>
            </div>
            <CloseButton onClick={() => setConfirming(false)} />
          </div>
          <div className="dbody">
            <div className="files" style={{ maxHeight: 200, overflow: "auto" }}>
              {dirty.map((f) => <div key={f}>{f}</div>)}
            </div>
          </div>
          <div className="dfoot">
            <button className="btn ghost" onClick={() => setConfirming(false)}>Cancel</button>
            <button className="btn danger solid" onClick={() => archive(true, true)}>Discard and remove</button>
          </div>
        </Dialog>
      )}
    </div>
  );
}
