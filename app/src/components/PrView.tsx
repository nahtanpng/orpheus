import { useEffect, useState } from "react";
import { type Agent, api, type PrCheck, type PrStatus } from "../lib/ipc";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";

const DOT: Record<PrCheck["outcome"], string> = { passed: "done", failed: "turn", pending: "working", skipped: "idle" };

/** What is worth sending: failures and comments from the team, not sent yet. */
const suggested = (pr: PrStatus) =>
  [
    ...pr.checks.filter((c) => c.outcome === "failed" && !c.sent),
    ...pr.comments.filter((c) => c.trusted && !c.sent),
  ].map((c) => c.key);

export function PrView({ agent, onOpen }: { agent: Agent; onOpen: () => void }) {
  const t = useT();
  const { fail, toast } = useApp.getState();
  const [pr, setPr] = useState<PrStatus | null>();
  const [error, setError] = useState("");
  const [picked, setPicked] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [round, setRound] = useState(0);

  useEffect(() => {
    let stale = false;
    setPr(undefined);
    setError("");
    api
      .prStatus(agent.id)
      .then((next) => {
        if (stale) return;
        setPr(next);
        setPicked(next ? suggested(next) : []);
      })
      .catch((e) => !stale && setError(String(e)));
    return () => {
      stale = true;
    };
  }, [agent.id, round]);

  const send = () => {
    setBusy(true);
    api
      .sendPrFeedback(agent.id, picked)
      .then(() => {
        toast({ text: texts().pr.sentToast });
        setRound((n) => n + 1);
      })
      .catch((e) => fail(e, texts().pr.nothingSent))
      .finally(() => setBusy(false));
  };
  const auto = (
    <button
      className={`opt ${agent.auto_fix ? "on" : ""}`}
      role="switch"
      aria-checked={agent.auto_fix}
      title={t.pr.autoFixTitle}
      onClick={() => api.setAutoFix(agent.id, !agent.auto_fix).catch((e) => fail(e))}
    >
      <span className="sw" aria-hidden />{t.pr.autoFix}
    </button>
  );
  const toggle = (key: string) => setPicked(picked.includes(key) ? picked.filter((k) => k !== key) : [...picked, key]);
  const refresh = <button className="btn sm ghost" onClick={() => setRound((n) => n + 1)}>{t.info.refresh}</button>;

  if (!pr)
    return (
      <div style={{ flex: 1, overflow: "auto", padding: 16, display: "flex", flexDirection: "column", gap: 12, alignItems: "flex-start" }}>
        {error ? <span className="err" style={{ whiteSpace: "pre-wrap" }}>{error}</span> : <span className="meta">{pr === null ? t.pr.none : t.newTask.askingGitHub}</span>}
        {pr === null && <button className="btn sm" onClick={onOpen}>{t.panel.openPr}</button>}
        {(error || pr === null) && refresh}
        {pr === null && auto}
      </div>
    );

  return (
    <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
      <div style={{ flex: 1, overflow: "auto", padding: 16, display: "flex", flexDirection: "column", gap: 16 }}>
        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <div className="row">
            <strong style={{ fontWeight: 600 }}>Pull request #{pr.number}</strong>
            <span style={{ marginLeft: "auto" }} />
            <button className="btn sm" onClick={() => api.openUrl(pr.url).catch((e) => fail(e))}>{t.pr.viewOnGitHub}</button>
          </div>
          <div className="row">
            {auto}
            <span style={{ marginLeft: "auto" }} />
            {refresh}
          </div>
        </div>
        <section style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          <span className="muted" style={{ fontSize: 13 }}>{t.pr.checks}</span>
          {pr.checks.length === 0 && <span className="meta">{t.pr.noChecks}</span>}
          {pr.checks.map((c) => (
            <label key={c.key} className="row" style={{ gap: 8, fontSize: 13 }}>
              <input type="checkbox" disabled={c.outcome !== "failed"} checked={picked.includes(c.key)} onChange={() => toggle(c.key)} />
              <span className={`dot ${DOT[c.outcome]}`} />
              <span className="ell">{c.name}</span>
              <span className="meta">{t.pr.outcomes[c.outcome]}{c.sent && ` · ${t.pr.sent}`}</span>
            </label>
          ))}
        </section>
        <section style={{ display: "flex", flexDirection: "column", gap: 10 }}>
          <span className="muted" style={{ fontSize: 13 }}>{t.pr.unresolved}</span>
          {pr.comments.length === 0 && <span className="meta">{t.pr.noComments}</span>}
          {pr.comments.map((c) => (
            <label key={c.key} className="row" style={{ gap: 8, fontSize: 13, alignItems: "flex-start" }}>
              <input type="checkbox" checked={picked.includes(c.key)} onChange={() => toggle(c.key)} />
              <span style={{ minWidth: 0 }}>
                <span className="meta">
                  {c.author}
                  {c.path && <span className="mono"> · {c.path}{c.line ? `:${c.line}` : ""}</span>}
                  {!c.trusted && ` · ${t.pr.notCollaborator}`}
                  {c.sent && ` · ${t.pr.sent}`}
                </span>
                <span style={{ display: "block", whiteSpace: "pre-wrap", wordBreak: "break-word" }}>{c.body}</span>
              </span>
            </label>
          ))}
        </section>
      </div>
      <div className="banner" style={{ borderBottom: 0, borderTop: "1px solid var(--line)" }}>
        <span className="meta">{agent.state === "needs_you" ? t.diff.answerFirst : agent.state === "exited" ? t.pr.willResume : ""}</span>
        <span style={{ marginLeft: "auto" }} />
        <button className="btn sm white" disabled={busy || !picked.length || agent.state === "needs_you"} onClick={send}>
          {busy ? t.pr.sending : t.pr.send(picked.length)}
        </button>
      </div>
    </div>
  );
}
