import { Code, Download, Pause, RotateCw, TriangleAlert, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { type Agent, api, type EditorProgress } from "../lib/ipc";
import { useT } from "../i18n/useT";
import { t as texts } from "../i18n";
import { useApp } from "../store/app";
import { columnOf } from "../store/board";

type Phase =
  | { kind: "loading" }
  | { kind: "missing"; size: number }
  | { kind: "installing"; progress: EditorProgress | null }
  | { kind: "starting" }
  | { kind: "ready"; url: string }
  | { kind: "error"; message: string };

const mb = (bytes: number) => `${Math.round(bytes / 1_000_000)} MB`;

/**
 * VS Code in the browser (code-server), running on this computer, on the
 * task's folder. It stays mounted once opened, so going to the terminal and
 * back does not reload it.
 */
export function EditorView({ agent, active }: { agent: Agent; active: boolean }) {
  const t = useT();
  const [phase, setPhase] = useState<Phase>({ kind: "loading" });
  const [dismissed, setDismissed] = useState(false);
  const { fail } = useApp.getState();
  const id = agent.id;
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
    };
  }, []);
  const show = useCallback((next: Phase) => alive.current && setPhase(next), []);

  const start = useCallback(() => {
    show({ kind: "starting" });
    api.editorStart(id).then((url) => show({ kind: "ready", url })).catch((e) => show({ kind: "error", message: String(e) }));
  }, [id, show]);

  const install = useCallback(async () => {
    show({ kind: "installing", progress: null });
    const stop = await api.onEditorProgress((progress) => show({ kind: "installing", progress }));
    try {
      await api.editorInstall();
      stop();
      start();
    } catch (e) {
      stop();
      show({ kind: "error", message: String(e) });
    }
  }, [start, show]);

  const check = useCallback(() => {
    show({ kind: "loading" });
    api
      .editorStatus()
      .then((status) => {
        if (status.installed) start();
        else if (!status.supported) show({ kind: "error", message: texts().webEditor.unsupported });
        else if (status.installing) show({ kind: "installing", progress: null });
        else show({ kind: "missing", size: status.size });
      })
      .catch((e) => show({ kind: "error", message: String(e) }));
  }, [start, show]);

  useEffect(check, [check]);

  const working = columnOf(agent.state) === "working";

  return (
    <div style={{ position: "absolute", inset: 0, display: active ? "flex" : "none", flexDirection: "column", background: "var(--bg)", zIndex: 1 }} inert={!active}>
      {phase.kind === "ready" && working && !dismissed && (
        <div className="banner" role="status">
          <TriangleAlert size={15} aria-hidden style={{ color: "var(--muted)", flex: "none" }} />
          <span style={{ fontSize: 13, flex: 1 }}>{t.webEditor.agentEditing}</span>
          <button type="button" className="btn sm" onClick={() => api.pause(id).catch((e) => fail(e))}>
            <Pause size={14} />{t.agent.pause}
          </button>
          <button type="button" className="btn sm ghost" aria-label={t.common.dismiss} style={{ width: 28, padding: 0, justifyContent: "center" }} onClick={() => setDismissed(true)}>
            <X size={14} />
          </button>
        </div>
      )}
      {phase.kind === "ready" ? (
        <iframe title={t.agent.editor} src={phase.url} allow="clipboard-read; clipboard-write" style={{ flex: 1, minHeight: 0, width: "100%", border: 0, background: "var(--bg)" }} />
      ) : (
        <div style={{ flex: 1, display: "flex", alignItems: "center", justifyContent: "center", padding: 24 }}>
          <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 12, textAlign: "center", maxWidth: 420, width: "100%" }}>
            <Message phase={phase} agent={agent} onInstall={() => void install()} onRetry={check} />
          </div>
        </div>
      )}
    </div>
  );
}

function Message({ phase, agent, onInstall, onRetry }: { phase: Phase; agent: Agent; onInstall: () => void; onRetry: () => void }) {
  const t = useT();
  const { fail } = useApp.getState();
  switch (phase.kind) {
    case "loading":
    case "starting":
      return (
        <>
          <span className="dot working" />
          <span style={{ color: "var(--muted)" }}>{phase.kind === "starting" ? t.webEditor.starting : t.webEditor.looking}</span>
        </>
      );
    case "missing":
      return (
        <>
          <span className="ic"><Code size={18} aria-hidden /></span>
          <h2 style={{ fontSize: 18, fontWeight: 600 }}>{t.webEditor.title}</h2>
          <p style={{ color: "var(--muted)", fontSize: 13 }}>
            {t.webEditor.what}
          </p>
          <button type="button" className="btn white" onClick={onInstall}>
            <Download size={14} />{t.webEditor.download}
            <span className="meta" style={{ color: "inherit", opacity: 0.6 }}>{mb(phase.size)}</span>
          </button>
          <button type="button" className="btn sm ghost" onClick={() => void api.openInEditor(agent.id).catch((e) => fail(e))}>{t.webEditor.openOwnInstead}</button>
        </>
      );
    case "installing": {
      const p = phase.progress;
      const pct = p && p.total > 0 ? Math.min(100, Math.round((p.done / p.total) * 100)) : 0;
      return (
        <>
          <span style={{ fontWeight: 600 }}>{p ? t.webEditor.steps[p.phase] : t.webEditor.preparing}</span>
          <div role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100} style={{ width: "100%", height: 8, borderRadius: 4, background: "var(--s3)", overflow: "hidden" }}>
            <div style={{ width: `${pct}%`, height: "100%", background: "var(--text)", transition: "width .25s" }} />
          </div>
          {p?.phase === "download" && <span className="meta mono">{t.settings.downloaded(mb(p.done), mb(p.total))} · {pct}%</span>}
        </>
      );
    }
    case "error":
      return (
        <>
          <span className="ic bad"><TriangleAlert size={18} aria-hidden /></span>
          <h2 style={{ fontSize: 18, fontWeight: 600 }}>{t.webEditor.didNotOpen}</h2>
          <pre className="cmd" style={{ width: "100%", textAlign: "left", maxHeight: 200, overflow: "auto" }}>{phase.message}</pre>
          <div className="row" style={{ gap: 8 }}>
            <button type="button" className="btn white" onClick={onRetry}><RotateCw size={14} />{t.common.retry}</button>
            <button type="button" className="btn ghost" onClick={() => void api.openInEditor(agent.id).catch((e) => fail(e))}>{t.webEditor.openOwn}</button>
          </div>
        </>
      );
    case "ready":
      return null;
  }
}
