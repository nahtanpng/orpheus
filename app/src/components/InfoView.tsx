import { RotateCw } from "lucide-react";
import { useEffect, useState } from "react";
import { type AgentInfo, api, type Doc } from "../lib/ipc";
import { useApp } from "../store/app";

const SECTIONS = ["Memory", "Context", "Rules", "Skills", "MCP servers", "Hooks"] as const;
type Section = (typeof SECTIONS)[number];

/** What shapes the agent's behaviour. Read-only. */
export function InfoView({ id }: { id: string }) {
  // Context grows with every turn, so it is read again when the state changes.
  const state = useApp((s) => s.agents[id]?.state);
  const bot = useApp((s) => s.agents[id]?.bot);
  const [section, setSection] = useState<Section>("Memory");
  const [info, setInfo] = useState<AgentInfo | null>(null);
  const [error, setError] = useState("");
  const [round, setRound] = useState(0);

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
    if (!info || s === "Context") return null;
    const lists = { Memory: info.memory, Rules: info.rules, Skills: info.skills, "MCP servers": info.mcp, Hooks: info.hooks };
    return lists[s].length;
  };

  return (
    <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
      <div className="row" style={{ flex: "none", flexWrap: "wrap", gap: 6, padding: "10px 16px", borderBottom: "1px solid var(--line)" }}>
        {SECTIONS.map((s) => (
          <button key={s} className={`opt ${section === s ? "on" : ""}`} aria-pressed={section === s} onClick={() => setSection(s)}>
            {s}
            <span className="meta">{count(s)}</span>
          </button>
        ))}
        <button className="btn sm ghost" style={{ marginLeft: "auto" }} onClick={() => setRound((r) => r + 1)}>
          <RotateCw size={14} />Refresh
        </button>
      </div>
      <div style={{ flex: 1, minHeight: 0, overflow: "auto", padding: 16, display: "flex", flexDirection: "column", gap: 10 }}>
        {error && <p className="err">{error}</p>}
        {!info && !error && <p className="meta">reading…</p>}
        {info?.problems.map((p) => (
          <p key={p.path} className="err">{p.path}: {p.error}</p>
        ))}
        {info && <Body info={info} section={section} bot={!!bot} />}
      </div>
    </div>
  );
}

function Body({ info, section, bot }: { info: AgentInfo; section: Section; bot: boolean }) {
  const none = (what: string) => <p className="muted">{what}</p>;
  switch (section) {
    case "Memory":
      return (
        <>
          {bot && (
            <button className="btn sm" style={{ alignSelf: "flex-start" }} onClick={() => useApp.getState().open({ name: "bots" })}>
              Edit on the Bots screen
            </button>
          )}
          {info.memory.length ? <Docs docs={info.memory} /> : none("No memory files.")}
        </>
      );
    case "Context": {
      const c = info.context;
      if (!c) return none("Not known yet. It shows up after the agent's first answer.");
      const percent = Math.min(100, (c.used_tokens / c.window_tokens) * 100);
      return (
        <>
          <p>
            <strong>{percent.toFixed(0)}%</strong> of the context window in use
          </p>
          <div role="meter" aria-label="Context in use" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(percent)} style={{ height: 8, flex: "none", borderRadius: 99, background: "var(--s3)", overflow: "hidden" }}>
            <div style={{ width: `${percent}%`, height: "100%", background: "var(--text)" }} />
          </div>
          <p className="meta">
            {c.used_tokens.toLocaleString("en-US")} of {c.window_tokens.toLocaleString("en-US")} tokens
            {c.model && ` · ${c.model}`}
          </p>
        </>
      );
    }
    case "Rules":
      return info.rules.length ? <Docs docs={info.rules} /> : none("No rules or permissions.");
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
        none("No skills.")
      );
    case "MCP servers":
      return info.mcp.length ? (
        <>
          {info.mcp.map((s) => (
            <Entry key={`${s.scope}/${s.name}`} name={s.name} scope={`${s.scope} · ${s.transport}`}>
              <span className="mono" style={{ fontSize: 12 }}>{s.target}</span>
            </Entry>
          ))}
        </>
      ) : (
        none("No MCP servers configured.")
      );
    case "Hooks":
      return info.hooks.length ? (
        <>
          {info.hooks.map((h, i) => (
            <Entry key={i} name={h.event} scope={h.orpheus ? "added by Orpheus" : h.scope}>
              <span className="mono" style={{ fontSize: 12, overflowWrap: "anywhere" }}>{h.command}</span>
            </Entry>
          ))}
        </>
      ) : (
        none("No hooks.")
      );
  }
}

function Docs({ docs }: { docs: Doc[] }) {
  return (
    <>
      {docs.map((d, i) => (
        <details key={`${d.scope}/${d.path}`} className="files" open={i === 0}>
          <summary style={{ cursor: "pointer", overflowWrap: "anywhere" }}>
            <span className="muted">{d.scope}</span> {d.path}
          </summary>
          <pre className="doc" style={{ paddingTop: 8, overflowWrap: "anywhere" }}>{d.content || "(empty)"}</pre>
        </details>
      ))}
    </>
  );
}

function Entry({ name, scope, title, children }: { name: string; scope: string; title?: string; children: React.ReactNode }) {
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
