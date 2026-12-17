import { ChevronDown, ChevronRight, RotateCw } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { type Agent, type AgentInfo, api, type Doc } from "../lib/ipc";
import { locale } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { breakdown, compact, estimate, totalTokens } from "../store/board";
import { AgentRow } from "./AgentRow";
import { Thread } from "./ui";

/** The task at a glance, its workers and conversation, and what shapes the agent. */
export function InfoView({ agent }: { agent: Agent }) {
  const t = useT();
  const id = agent.id;
  const lead = useApp((s) => s.agents[agent.parent ?? ""]);
  const workers = useApp(useShallow((s) => Object.values(s.agents).filter((a) => a.parent === id).sort((a, b) => a.created_at - b.created_at)));
  const messages = useApp(useShallow((s) => s.messages.filter((m) => m.from_agent === id || m.to_agent === id)));
  const { open, fail } = useApp.getState();
  const shell = agent.kind === "shell";

  return (
    <div style={{ flex: 1, minHeight: 0, overflow: "auto" }}>
      <div style={{ padding: "14px 16px", borderBottom: "1px solid var(--line)", display: "grid", gridTemplateColumns: "auto minmax(0,1fr)", gap: "6px 14px", fontSize: 13 }}>
        <span className="muted">{agent.worktree ? "Worktree" : t.settings.folder}</span>
        <span className="mono ell" style={{ fontSize: 12 }} title={agent.cwd}>{agent.cwd}</span>
        <span className="muted">{t.info.branch}</span>
        <span className="mono ell" style={{ fontSize: 12 }}>{agent.branch ?? t.card.noGit}</span>
        {agent.issue && (
          <>
            <span className="muted">Issue</span>
            <button className="btn sm ghost" style={{ justifySelf: "start" }} onClick={() => api.openUrl(agent.issue!.url).catch((e) => fail(e))}>#{agent.issue.number}</button>
          </>
        )}
        {!shell && (
          <>
            <span className="muted">{t.info.subagents}</span>
            <span>{agent.subagents ? t.info.running(agent.subagents) : t.info.none}</span>
            <span className="muted">{t.info.spend}</span>
            <span title={breakdown(agent.total.tokens)}>
              {totalTokens(agent.total.tokens) ? `${compact(totalTokens(agent.total.tokens))} tokens · ${estimate(agent.total)} ${t.info.est}` : "—"}
            </span>
          </>
        )}
        {lead && (
          <>
            <span className="muted">{t.info.coordinator}</span>
            <button className="btn sm ghost ell" style={{ justifySelf: "start", maxWidth: "100%" }} title={lead.title} onClick={() => open({ name: "agent", id: lead.id })}>{lead.title || t.common.untitled}</button>
          </>
        )}
        {agent.report && (
          <>
            <span className="muted">{t.info.report}</span>
            <span title={agent.report.summary} className="clamp">{t.info.outcomes[agent.report.outcome] ?? agent.report.outcome}: {agent.report.summary}</span>
          </>
        )}
        <span className="muted">{t.info.started}</span>
        <span>{agent.created_at ? new Date(agent.created_at).toLocaleString(locale(), { dateStyle: "short", timeStyle: "short" }) : "—"}</span>
      </div>
      {workers.length > 0 && (
        <Group title={t.info.workers} count={workers.length}>
          <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
            {workers.map((w) => <AgentRow key={w.id} agent={w} label={w.title || t.common.untitled} now={Date.now()} />)}
          </div>
        </Group>
      )}
      {!shell && messages.length > 0 && (
        <Group title={t.info.botConversation} count={messages.length}>
          <div style={{ display: "flex", flexDirection: "column", gap: 18 }}>
            <Thread messages={messages} />
          </div>
        </Group>
      )}
      {!shell && <Shaping agent={agent} />}
    </div>
  );
}

function Group({ title, count, action, children }: { title: string; count?: number; action?: ReactNode; children: ReactNode }) {
  return (
    <section style={{ padding: "10px 16px", borderBottom: "1px solid var(--line)", display: "flex", flexDirection: "column", gap: 8 }}>
      <div className="row">
        <strong style={{ fontWeight: 600, fontSize: 13 }}>{title}</strong>
        <span style={{ marginLeft: "auto" }} />
        {count !== undefined && <span className="meta">{count}</span>}
        {action}
      </div>
      {children}
    </section>
  );
}

const SECTIONS = ["Memory", "Context", "Rules", "Skills", "MCP servers", "Hooks"] as const;
type Section = (typeof SECTIONS)[number];

/** What shapes the agent's behaviour. Read-only. */
function Shaping({ agent }: { agent: Agent }) {
  const t = useT();
  const { id, state, bot } = agent;
  const [section, setSection] = useState<Section | null>("Context");
  const [info, setInfo] = useState<AgentInfo | null>(null);
  const [error, setError] = useState("");
  const [round, setRound] = useState(0);

  // Context grows with every turn, so it is read again when the state changes.
  useEffect(() => {
    let stale = false;
    api
      .aiInfo(id)
      .then((i) => !stale && (setInfo(i), setError("")))
      .catch((e) => !stale && setError(String(e)));
    return () => {
      stale = true;
    };
  }, [id, state, round]);

  const count = (s: Section) => {
    if (!info) return null;
    if (s === "Context") return info.context && `${percent(info.context).toFixed(0)}%`;
    const lists = { Memory: info.memory, Rules: info.rules, Skills: info.skills, "MCP servers": info.mcp, Hooks: info.hooks };
    return lists[s].length;
  };

  return (
    <Group
      title={t.info.shapes}
      action={
        <button className="btn sm ghost" onClick={() => setRound((r) => r + 1)}>
          <RotateCw size={14} />{t.info.refresh}
        </button>
      }
    >
      {error && <p className="err">{error}</p>}
      {!info && !error && <p className="meta">{t.info.reading}</p>}
      {info?.problems.map((p) => (
        <p key={p.path} className="err">{p.path}: {p.error}</p>
      ))}
      <div>
        {SECTIONS.map((s) => (
          <div key={s} style={{ borderTop: "1px solid var(--line)" }}>
            <button className="row" style={{ width: "100%", minHeight: 36, fontSize: 13, textAlign: "left" }} aria-expanded={section === s} onClick={() => setSection(section === s ? null : s)}>
              {section === s ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
              {t.info.sections[s]}
              <span className="meta" style={{ marginLeft: "auto" }}>{count(s)}</span>
            </button>
            {info && section === s && (
              <div style={{ display: "flex", flexDirection: "column", gap: 10, padding: "0 0 10px 21px", fontSize: 13 }}>
                <Body info={info} section={s} bot={!!bot} />
              </div>
            )}
          </div>
        ))}
      </div>
    </Group>
  );
}

const percent = (c: NonNullable<AgentInfo["context"]>) => Math.min(100, (c.used_tokens / c.window_tokens) * 100);

function Body({ info, section, bot }: { info: AgentInfo; section: Section; bot: boolean }) {
  const t = useT();
  const none = (what: string) => <p className="muted">{what}</p>;
  switch (section) {
    case "Memory":
      return (
        <>
          {bot && (
            <button className="btn sm" style={{ alignSelf: "flex-start" }} onClick={() => useApp.getState().open({ name: "bots" })}>
              {t.info.editOnBots}
            </button>
          )}
          {info.memory.length ? <Docs docs={info.memory} /> : none(t.info.noMemory)}
        </>
      );
    case "Context": {
      const c = info.context;
      if (!c) return none(t.info.noContext);
      return (
        <>
          <p>
            <strong>{percent(c).toFixed(0)}%</strong> {t.info.ofWindow}
          </p>
          <div role="meter" aria-label={t.info.contextInUse} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(percent(c))} style={{ height: 6, flex: "none", borderRadius: 99, background: "var(--s3)", overflow: "hidden" }}>
            <div style={{ width: `${percent(c)}%`, height: "100%", background: "var(--text)" }} />
          </div>
          <p className="meta">
            {t.info.tokensOf(c.used_tokens.toLocaleString(locale()), c.window_tokens.toLocaleString(locale()))}
            {c.model && ` · ${c.model}`}
          </p>
        </>
      );
    }
    case "Rules":
      return info.rules.length ? <Docs docs={info.rules} /> : none(t.info.noRules);
    case "Skills":
      return info.skills.length ? (
        <>
          {info.skills.map((s) => (
            <Entry key={s.path} name={s.name} scope={s.scope} title={s.path}>
              <span className="muted">{s.description}</span>
            </Entry>
          ))}
        </>
      ) : (
        none(t.info.noSkills)
      );
    case "MCP servers":
      return info.mcp.length ? (
        <>
          {info.mcp.map((s) => (
            <Entry key={`${s.scope}/${s.name}`} name={s.name} scope={`${s.scope} · ${s.transport}`}>
              <span className="mono" style={{ fontSize: 12, overflowWrap: "anywhere" }}>{s.target}</span>
            </Entry>
          ))}
        </>
      ) : (
        none(t.info.noMcp)
      );
    case "Hooks":
      return info.hooks.length ? (
        <>
          {info.hooks.map((h, i) => (
            <Entry key={i} name={h.event} scope={h.orpheus ? t.info.addedByOrpheus : h.scope}>
              <span className="mono" style={{ fontSize: 12, overflowWrap: "anywhere" }}>{h.command}</span>
            </Entry>
          ))}
        </>
      ) : (
        none(t.info.noHooks)
      );
  }
}

function Docs({ docs }: { docs: Doc[] }) {
  const t = useT();
  return (
    <>
      {docs.map((d, i) => (
        <details key={`${d.scope}/${d.path}`} className="files" open={i === 0}>
          <summary style={{ cursor: "pointer", overflowWrap: "anywhere" }}>
            <span className="muted">{d.scope}</span> {d.path}
          </summary>
          <pre className="doc" style={{ paddingTop: 8, overflowWrap: "anywhere" }}>{d.content || `(${t.bots.emptyFile})`}</pre>
        </details>
      ))}
    </>
  );
}

function Entry({ name, scope, title, children }: { name: string; scope: string; title?: string; children: ReactNode }) {
  return (
    <div title={title} style={{ display: "flex", flexDirection: "column", gap: 4, paddingBottom: 10, borderBottom: "1px solid var(--line)" }}>
      <div className="row">
        <strong className="ell" style={{ fontWeight: 600 }}>{name}</strong>
        <span className="meta" style={{ marginLeft: "auto", whiteSpace: "nowrap" }}>{scope}</span>
      </div>
      {children}
    </div>
  );
}
