import { Clock, GitBranch, Leaf } from "lucide-react";
import type { Agent } from "../lib/ipc";
import { useApp } from "../store/app";
import { baseName, canResume, columnOf, elapsed, estimate, totalTokens } from "../store/board";
import { AgentRow } from "./AgentRow";
import { CardQuestion } from "./QuestionActions";
import { Avatar } from "./Sprite";

export function AgentCard({ agent, now, workers = [] }: { agent: Agent; now: number; workers?: Agent[] }) {
  const open = useApp((s) => s.open);
  const column = columnOf(agent.state);
  const show = () => open({ name: "agent", id: agent.id });
  const time = elapsed(agent.state_since, now);
  const message =
    agent.state === "exited"
      ? `Exited (code ${agent.exit_code ?? "?"}).`
      : agent.waiting_on
        ? `Waiting for ${agent.waiting_on}.`
        : agent.last_message;

  const asking = column === "turn" || workers.some((w) => columnOf(w.state) === "turn");
  const reported = workers.filter((w) => w.report).length;

  return (
    <article className={`card ${asking ? "turn" : ""}`}>
      <div className="row">
        <Avatar bot={agent.bot} />
        <span style={{ minWidth: 0 }}>
          <span className="mono ell" style={{ display: "block", fontSize: 13, fontWeight: 500 }}>
            {agent.bot ?? agent.kind}
          </span>
          <span className="meta ell" style={{ display: "block" }}>{baseName(agent.project)}</span>
        </span>
        <span className={`meta ${column === "turn" ? "tm-turn" : ""}`} style={{ marginLeft: "auto", whiteSpace: "nowrap" }}>
          {column === "turn" && time !== "now" ? `${time} ago` : time}
        </span>
      </div>
      <button className="stretch clamp" onClick={show}>{agent.title || "untitled"}</button>
      {agent.question ? (
        <CardQuestion agent={agent} onOpen={show} />
      ) : (
        message && <span className="clamp muted">{message}</span>
      )}
      {column === "done" && agent.worktree && (
        <div className="lift row">
          <button className="btn sm" onClick={() => open({ name: "agent", id: agent.id, tab: "diff" })}>
            Review diff
          </button>
        </div>
      )}
      {canResume(agent) && (
        <div className="lift row">
          <button className="btn sm" onClick={() => void useApp.getState().resume(agent.id)}>
            Resume
          </button>
        </div>
      )}
      {workers.length > 0 && (
        <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
          <span className="meta">{workers.length} {workers.length === 1 ? "worker" : "workers"} · {reported} reported</span>
          {workers.map((w) => <AgentRow key={w.id} agent={w} label={w.title || "untitled"} now={now} />)}
        </div>
      )}
      <div className="row meta" style={{ paddingTop: 8, borderTop: "1px solid var(--line)" }}>
        <GitBranch size={12} aria-hidden />
        <span className="ell">{agent.branch ?? "no git"}</span>
        {agent.issue && <span style={{ whiteSpace: "nowrap" }}>#{agent.issue.number}</span>}
        <span style={{ marginLeft: "auto" }} />
        {agent.automation && <Clock size={12} role="img" aria-label={`Started by ${agent.automation}`} />}
        {agent.saving && <Leaf size={12} role="img" aria-label="Saving tokens" />}
        {totalTokens(agent.total.tokens) > 0 && (
          <span style={{ whiteSpace: "nowrap" }} title="Estimated spend">{estimate(agent.total)}</span>
        )}
        {(agent.added > 0 || agent.removed > 0) && (
          <span style={{ whiteSpace: "nowrap" }}>
            <span style={{ color: "var(--done)" }}>+{agent.added}</span>{" "}
            <span style={{ color: "var(--del)" }}>−{agent.removed}</span>
          </span>
        )}
      </div>
    </article>
  );
}
