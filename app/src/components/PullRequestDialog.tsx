import { useEffect, useRef, useState } from "react";
import { type Agent, api } from "../lib/ipc";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { CloseButton, Dialog } from "./ui";

export function PullRequestDialog({ agent, onClose, onOpened }: { agent: Agent; onClose: () => void; onOpened: (url: string) => void }) {
  const t = useT();
  const { fail, toast } = useApp.getState();
  const [title, setTitle] = useState(agent.title);
  const [body, setBody] = useState("");
  const [base, setBase] = useState(agent.base_branch ?? "");
  const [draft, setDraft] = useState(false);
  const [busy, setBusy] = useState(false);
  // The suggested text arrives after the dialog opens; it must not erase what was already typed.
  const typed = useRef(false);

  useEffect(() => {
    api
      .prDraft(agent.id)
      .then((d) => (typed.current || setBody(d.body), setBase(d.base)))
      .catch((e) => fail(e));
  }, [agent.id, fail]);

  const create = () => {
    if (busy || !title.trim()) return;
    setBusy(true);
    api
      .createPr(agent.id, title, body, draft)
      .then((url) => {
        onOpened(url);
        onClose();
        toast({ text: texts().pr.opened });
      })
      .catch((e) => {
        fail(e, texts().pr.notOpened);
        setBusy(false);
      });
  };

  return (
    <Dialog label={t.panel.openPr} width={620} top={80} onClose={onClose} onConfirm={create}>
      <div className="dhead">
        <div style={{ flex: 1, minWidth: 0 }}>
          <h2>{t.panel.openPr}</h2>
          <span className="meta ell">
            {agent.branch} → {base}. {t.pr.pushedFirst}
          </span>
        </div>
        <CloseButton onClick={onClose} />
      </div>
      <div className="dbody">
        <input aria-label={t.pr.titleField} className="field" autoFocus placeholder={t.pr.titleField} value={title} onChange={(e) => setTitle(e.target.value)} />
        <textarea aria-label={t.pr.description} className="docedit" style={{ height: 200 }} placeholder={t.pr.description} value={body} onChange={(e) => ((typed.current = true), setBody(e.target.value))} />
        <button className={`opt ${draft ? "on" : ""}`} style={{ alignSelf: "flex-start" }} role="switch" aria-checked={draft} onClick={() => setDraft(!draft)}>
          <span className="sw" aria-hidden />{t.pr.draft}
        </button>
      </div>
      <div className="dfoot">
        <button className="btn ghost" onClick={onClose}>{t.common.cancel}</button>
        <button className="btn white" disabled={busy || !title.trim()} onClick={create}>
          {busy ? t.pr.opening : t.panel.openPr}<span className="kbd">Ctrl Enter</span>
        </button>
      </div>
    </Dialog>
  );
}
