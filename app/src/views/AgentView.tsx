import { AgentRow } from "../components/AgentRow";
import { ArrowLeft, Pause } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { DiffView } from "../components/DiffView";
import { InfoView } from "../components/InfoView";
import { MergeDialog } from "../components/MergeDialog";
import { PrView } from "../components/PrView";
import { PullRequestDialog } from "../components/PullRequestDialog";
import { AgentQuestion } from "../components/QuestionActions";
import { Avatar } from "../components/Sprite";
import { useFileDrop } from "../lib/useFileDrop";
import { Terminal } from "../components/Terminal";
import { CloseButton, Dialog, Thread } from "../components/ui";
import { type Agent, api } from "../lib/ipc";
import { useApp } from "../store/app";
import { baseName, breakdown, canResume, columnOf, compact, elapsed, estimate, STATE_NAMES, totalTokens } from "../store/board";

const CHIP = {
  turn: { background: "var(--turn-soft)", color: "var(--turn)" },
  done: { background: "var(--done-soft)", color: "var(--done)" },
  working: { background: "var(--s3)", color: "var(--text)" },
  idle: { background: "var(--s3)", color: "var(--muted)" },
};

export function AgentView({ id, initialTab }: { id: string; initialTab?: "term" | "diff" }) {
  const agent = useApp((s) => s.agents[id]);
  const messages = useApp(useShallow((s) => s.messages.filter((m) => m.from_agent === id || m.to_agent === id)));
  const rivals = useApp((s) => Object.values(s.agents).filter((a) => a.id !== id && a.race && a.race === s.agents[id]?.race).length);
  const lead = useApp((s) => s.agents[s.agents[id]?.parent ?? ""]);
  const workers = useApp(useShallow((s) => Object.values(s.agents).filter((a) => a.parent === id).sort((a, b) => a.created_at - b.created_at)));
  const { open, fail, toast } = useApp.getState();
  const [tab, setTab] = useState<"term" | "diff" | "pr" | "info">(initialTab ?? "term");
  const [reply, setReply] = useState("");
  const field = useRef<HTMLInputElement>(null);
  const [merging, setMerging] = useState(false);
  const [proposing, setProposing] = useState(false);
  const [prUrl, setPrUrl] = useState<string | null>(null);
  // A dialog on top takes the files instead.
  const modal = useApp((s) => s.modal);
  const drop = useFileDrop(field, setReply, !modal && !merging && !proposing);
  // Only asks `gh` when the banner that shows the answer is on screen.
  const reviewing = tab === "diff" && !!agent?.worktree && (agent.added > 0 || agent.removed > 0);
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
    if (initialTab) setTab(initialTab);
  }, [initialTab]);

  if (!agent) return <main className="shell"><p className="meta" style={{ padding: 20 }}>agent archived</p></main>;
  const column = columnOf(agent.state);
  const exited = agent.state === "exited";
  const shell = agent.kind === "shell";
  const time = elapsed(agent.state_since, now);
  const who = agent.bot ?? agent.kind;

  const send = () => {
    if (!reply.trim()) return;
    api
      .instruct(id, reply)
      .then(() => (setReply(""), toast({ text: `Instruction sent to ${who}.` })))
      .catch((e) => fail(e, "The instruction was not sent"));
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
        <span className="row" style={{ gap: 6, flex: "none", height: 26, padding: "0 10px", borderRadius: 99, fontWeight: 600, fontSize: 13, whiteSpace: "nowrap", ...CHIP[column] }}>
          <span className={`dot ${column}`} />
          {exited ? `Exited (code ${agent.exit_code ?? "?"})` : `${STATE_NAMES[column]} · ${column === "turn" && time !== "now" ? `${time} ago` : time}`}
        </span>
        {agent.race && rivals > 0 && (
          <button className="btn sm" onClick={() => open({ name: "race", id: agent.race! })}>Compare {rivals + 1} runners</button>
        )}
        {column === "working" && !shell && (
          <button className="btn sm" onClick={() => api.pause(id).catch((e) => fail(e))}><Pause size={14} />Pause</button>
        )}
        {!exited && <button className="btn sm ghost" onClick={() => void api.kill(id)}>Stop</button>}
      </header>
      <div style={{ flex: 1, minHeight: 0, display: "flex" }}>
        <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column" }}>
          {!shell && (
            <div className="row" style={{ gap: 4, padding: "0 16px", height: 44, borderBottom: "1px solid var(--line)", flex: "none" }}>
              <button className={`tab ${tab === "term" ? "on" : ""}`} onClick={() => setTab("term")}>Terminal</button>
              <button className={`tab ${tab === "diff" ? "on" : ""}`} onClick={() => setTab("diff")}>
                Diff
                {(agent.added > 0 || agent.removed > 0) && (
                  <span className="mono" style={{ fontSize: 12 }}>
                    <span style={{ color: "var(--done)" }}>+{agent.added}</span> <span style={{ color: "var(--del)" }}>−{agent.removed}</span>
                  </span>
                )}
              </button>
              {agent.worktree && (
                <button className={`tab ${tab === "pr" ? "on" : ""}`} onClick={() => setTab("pr")}>PR</button>
              )}
              <button className={`tab ${tab === "info" ? "on" : ""}`} onClick={() => setTab("info")}>Info</button>
            </div>
          )}
          {tab === "diff" && (column === "done" || column === "idle") && agent.worktree && (agent.added > 0 || agent.removed > 0) && (
            <div className="banner" style={{ background: "var(--done-soft)", flexWrap: "wrap", rowGap: 8 }}>
              <span className="dot done" />
              <strong style={{ fontWeight: 600 }}>Ready for review.</strong>
              <span style={{ marginLeft: "auto" }} />
              {!exited && <button className="btn sm" onClick={() => (setTab("term"), setReply("Adjust: "))}>Request changes</button>}
              {prUrl ? (
                <button className="btn sm" onClick={() => api.openUrl(prUrl).catch((e) => fail(e))}>View PR</button>
              ) : (
                <button className="btn sm" onClick={() => setProposing(true)}>Open pull request</button>
              )}
              <button className="btn sm white" onClick={() => setMerging(true)}>Approve and merge</button>
            </div>
          )}
          {/* A resumed agent has a new terminal: the key attaches again. */}
          {tab === "term" || shell ? (
            <Terminal key={exited ? "exited" : "live"} id={id} />
          ) : tab === "diff" ? (
            <DiffView id={id} />
          ) : tab === "pr" ? (
            // Loads again once a pull request has just been opened.
            <PrView key={prUrl} agent={agent} onOpen={() => setProposing(true)} />
          ) : (
            <InfoView id={id} />
          )}
          {exited ? (
            <Ended agent={agent} />
          ) : (
            !shell && (
              <div className="composer">
                {agent.question && <AgentQuestion key={agent.question.id} agent={agent} />}
                <form className="row" style={{ gap: 8 }} onSubmit={(e) => (e.preventDefault(), send())}>
                  <input
                    aria-label={`Message to ${who}`}
                    className={`field ${drop.over ? "dropping" : ""}`}
                    ref={field}
                    onPaste={drop.onPaste}
                    style={{ flex: 1 }}
                    value={reply}
                    onChange={(e) => setReply(e.target.value)}
                    placeholder={agent.question ? "Or reply with a different instruction…" : `Send an instruction to ${who}…`}
                  />
                  <button className="btn" style={{ height: 36 }}>Send<span className="kbd">Enter</span></button>
                </form>
              </div>
            )
          )}
        </div>
        <aside className="side-panel" aria-label="Details and conversation">
          <div style={{ padding: 16, borderBottom: "1px solid var(--line)", display: "grid", gridTemplateColumns: "auto minmax(0,1fr)", gap: "6px 14px", fontSize: 13 }}>
            <span className="muted">{agent.worktree ? "Worktree" : "Folder"}</span>
            <span className="mono ell" style={{ fontSize: 12 }} title={agent.cwd}>{agent.cwd}</span>
            <span className="muted">Branch</span>
            <span className="mono ell" style={{ fontSize: 12 }}>{agent.branch ?? "no git"}</span>
            {agent.issue && (
              <>
                <span className="muted">Issue</span>
                <button className="btn sm ghost" style={{ justifySelf: "start" }} onClick={() => api.openUrl(agent.issue!.url).catch((e) => fail(e))}>#{agent.issue.number}</button>
              </>
            )}
            {!shell && (
              <>
                <span className="muted">Subagents</span>
                <span>{agent.subagents ? `${agent.subagents} running` : "none"}</span>
                <span className="muted">Spend</span>
                <span title={breakdown(agent.total.tokens)}>
                  {totalTokens(agent.total.tokens) ? `${compact(totalTokens(agent.total.tokens))} tokens · ${estimate(agent.total)} est.` : "—"}
                </span>
              </>
            )}
            {lead && (
              <>
                <span className="muted">Coordinator</span>
                <button className="btn sm ghost ell" style={{ justifySelf: "start", maxWidth: "100%" }} title={lead.title} onClick={() => open({ name: "agent", id: lead.id })}>{lead.title || "untitled"}</button>
              </>
            )}
            {agent.report && (
              <>
                <span className="muted">Report</span>
                <span title={agent.report.summary} className="clamp">{agent.report.outcome}: {agent.report.summary}</span>
              </>
            )}
            <span className="muted">Started</span>
            <span>{agent.created_at ? new Date(agent.created_at).toLocaleString("en-US", { dateStyle: "short", timeStyle: "short" }) : "—"}</span>
          </div>
          {workers.length > 0 && (
            <div style={{ flex: "none", maxHeight: 220, overflow: "auto", display: "flex", flexDirection: "column", gap: 2, padding: "10px 12px", borderBottom: "1px solid var(--line)" }}>
              <span style={{ fontWeight: 600, padding: "0 4px" }}>Workers</span>
              {workers.map((w) => <AgentRow key={w.id} agent={w} label={w.title || "untitled"} now={Date.now()} />)}
            </div>
          )}
          {!shell && (
            <>
              <div className="row" style={{ height: 44, padding: "0 16px", borderBottom: "1px solid var(--line)", flex: "none", fontWeight: 600 }}>
                Bot conversation<span className="meta" style={{ marginLeft: "auto", fontWeight: 400 }}>{messages.length}</span>
              </div>
              <div style={{ flex: 1, overflow: "auto", display: "flex", flexDirection: "column", gap: 18, padding: 16 }}>
                <Thread messages={messages} />
              </div>
            </>
          )}
        </aside>
      </div>
      {merging && <MergeDialog agent={agent} onClose={() => setMerging(false)} />}
      {proposing && <PullRequestDialog agent={agent} onClose={() => setProposing(false)} onOpened={setPrUrl} />}
    </main>
  );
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
