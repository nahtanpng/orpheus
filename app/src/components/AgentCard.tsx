import { Clock, GitBranch, Leaf } from "lucide-react";
import type { Agent } from "../lib/ipc";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { canResume, columnOf, contextIsFull, elapsed, estimate, totalTokens } from "../store/board";
import { AgentRow } from "./AgentRow";
import { showMenu } from "./ContextMenu";
import { agentMenu } from "./menus";
import { LimitNote } from "./LimitNote";
import { CardQuestion } from "./QuestionActions";
import { Avatar } from "./Sprite";
import { useProjectName } from "../lib/useProjectName";

export function AgentCard({ agent, now, workers = [] }: { agent: Agent; now: number; workers?: Agent[] }) {
  const t = useT();
  const pname = useProjectName();
  const open = useApp((s) => s.open);
  const column = columnOf(agent.state);
  const show = () => open({ name: "agent", id: agent.id });
  const time = elapsed(agent.state_since, now);
  const message =
    agent.state === "exited"
      ? `${t.common.exited(agent.exit_code)}.`
      : agent.waiting_on
        ? t.card.waitingFor(agent.waiting_on)
        : agent.last_message;

  const asking = column === "turn" || workers.some((w) => columnOf(w.state) === "turn");
  const reported = workers.filter((w) => w.report).length;

  return (
    <article className={`card ${asking ? "turn" : ""}`} onContextMenu={(e) => showMenu(e, agentMenu(agent))}>
      <div className="row">
        <Avatar bot={agent.bot} />
        <span style={{ minWidth: 0 }}>
          <span className="mono ell" style={{ display: "block", fontSize: 13, fontWeight: 500 }}>
            {agent.bot ?? agent.kind}
          </span>
          <span className="meta ell" style={{ display: "block" }}>{pname(agent.project)}</span>
        </span>
        <span className={`meta ${column === "turn" ? "tm-turn" : ""}`} style={{ marginLeft: "auto", whiteSpace: "nowrap" }}>
          {column === "turn" ? t.time.ago(time) : time}
        </span>
      </div>
      <button className="stretch clamp" onClick={show}>{agent.title || t.common.untitled}</button>
      {agent.question ? (
        <CardQuestion agent={agent} onOpen={show} />
      ) : (
        message && <span className="clamp muted">{message}</span>
      )}
      <LimitNote agents={[agent, ...workers]} now={now} />
      {contextIsFull(agent) && agent.state !== "exited" && (
        <span className="meta" title={t.card.contextHint}>{t.card.contextFull(agent.context_percent ?? 0)}</span>
      )}
      {column === "done" && agent.worktree && (
        <div className="lift row">
          <button className="btn sm" onClick={() => open({ name: "agent", id: agent.id, tab: "diff" })}>
            {t.card.reviewDiff}
          </button>
        </div>
      )}
      {canResume(agent) && (
        <div className="lift row">
          <button className="btn sm" onClick={() => void useApp.getState().resume(agent.id)}>
            {t.common.resume}
          </button>
        </div>
      )}
      {workers.length > 0 && (
        <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
          <span className="meta">{t.card.workers(workers.length, reported)}</span>
          {workers.map((w) => <AgentRow key={w.id} agent={w} label={w.title || t.common.untitled} now={now} />)}
        </div>
      )}
      <div className="row meta" style={{ paddingTop: 8, borderTop: "1px solid var(--line)" }}>
        <GitBranch size={12} aria-hidden />
        <span className="ell">{agent.branch ?? t.card.noGit}</span>
        {agent.issue && <span style={{ whiteSpace: "nowrap" }}>#{agent.issue.number}</span>}
        <span style={{ marginLeft: "auto" }} />
        {agent.automation && <Clock size={12} role="img" aria-label={t.card.startedBy(agent.automation)} />}
        {agent.saving && <Leaf size={12} role="img" aria-label={t.card.saving} />}
        {totalTokens(agent.total.tokens) > 0 && (
          <span style={{ whiteSpace: "nowrap" }} title={t.card.estimated}>{estimate(agent.total)}</span>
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
