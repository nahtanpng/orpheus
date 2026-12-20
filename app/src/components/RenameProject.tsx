import { useState } from "react";
import { api } from "../lib/ipc";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { baseName, projectName } from "../store/board";
import { CloseButton, Dialog } from "./ui";

/** Gives a project another name in Orpheus. Blank goes back to the folder's name. */
export function RenameProject({ project, onClose }: { project: string; onClose: () => void }) {
  const t = useT();
  const names = useApp((s) => s.settings.project_names);
  const [name, setName] = useState(projectName(project, names));
  const save = () => {
    const next = { ...useApp.getState().settings.project_names };
    const clean = name.trim();
    if (clean && clean !== baseName(project)) next[project] = clean;
    else delete next[project];
    api
      .saveSettings({ ...useApp.getState().settings, project_names: next })
      .then((saved) => (useApp.getState().apply({ type: "settings", settings: saved }), onClose()))
      .catch((e) => useApp.getState().fail(e, texts().menu.notRenamed));
  };
  return (
    <Dialog label={t.menu.renameTitle} width={480} top={160} onClose={onClose} onConfirm={save}>
      <div className="dhead">
        <div style={{ minWidth: 0, flex: 1 }}>
          <h2>{t.menu.renameTitle}</h2>
          <span className="muted ell" style={{ fontSize: 13 }} title={project}>{t.menu.renameHint(baseName(project))}</span>
        </div>
        <CloseButton onClick={onClose} />
      </div>
      <div className="dbody">
        <input aria-label={t.menu.renameTitle} className="field" autoFocus value={name} placeholder={baseName(project)} onChange={(e) => setName(e.target.value)} onFocus={(e) => e.currentTarget.select()} />
      </div>
      <div className="dfoot">
        <button className="btn ghost" onClick={onClose}>{t.common.cancel}</button>
        <button className="btn white" onClick={save}>{t.common.save}<span className="kbd">Ctrl Enter</span></button>
      </div>
    </Dialog>
  );
}
