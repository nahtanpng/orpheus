import { useEffect, useState } from "react";
import { type Agent, api } from "../lib/ipc";
import { useApp } from "../store/app";
import { CloseButton, Dialog } from "./ui";

export function PullRequestDialog({ agent, onClose, onOpened }: { agent: Agent; onClose: () => void; onOpened: (url: string) => void }) {
  const { fail, toast } = useApp.getState();
  const [title, setTitle] = useState(agent.title);
  const [body, setBody] = useState("");
  const [base, setBase] = useState(agent.base_branch ?? "");
  const [draft, setDraft] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    api
      .prDraft(agent.id)
      .then((d) => (setBody(d.body), setBase(d.base)))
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
        toast({ text: "Pull request opened." });
      })
      .catch((e) => {
        fail(e, "The pull request was not opened");
        setBusy(false);
      });
  };

  return (
    <Dialog label="Open pull request" width={620} top={80} onClose={onClose} onConfirm={create}>
      <div className="dhead">
        <div style={{ flex: 1, minWidth: 0 }}>
          <h2>Open pull request</h2>
          <span className="meta ell">
            {agent.branch} → {base}. The branch is pushed to origin first.
          </span>
        </div>
        <CloseButton onClick={onClose} />
      </div>
      <div className="dbody">
        <input aria-label="Title" className="field" autoFocus placeholder="Title" value={title} onChange={(e) => setTitle(e.target.value)} />
        <textarea aria-label="Description" className="docedit" style={{ height: 200 }} placeholder="Description" value={body} onChange={(e) => setBody(e.target.value)} />
        <button className={`opt ${draft ? "on" : ""}`} style={{ alignSelf: "flex-start" }} role="switch" aria-checked={draft} onClick={() => setDraft(!draft)}>
          <span className="sw" aria-hidden />Draft
        </button>
      </div>
      <div className="dfoot">
        <button className="btn ghost" onClick={onClose}>Cancel</button>
        <button className="btn white" disabled={busy || !title.trim()} onClick={create}>
          {busy ? "Opening…" : "Open pull request"}<span className="kbd">Ctrl Enter</span>
        </button>
      </div>
    </Dialog>
  );
}
