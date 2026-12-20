import { useCallback, useEffect, useState } from "react";
import { Avatar, Filo } from "../components/Sprite";
import { api, type Archived } from "../lib/ipc";
import { locale, t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import {  } from "../store/board";
import { useProjectName } from "../lib/useProjectName";

import { Skeleton } from "../components/ui";
import { showMenu } from "../components/ContextMenu";
import { archivedMenu } from "../components/menus";
export function ArchiveView() {
  const t = useT();
  const pname = useProjectName();
  const { fail, toast } = useApp.getState();
  const [list, setList] = useState<Archived[]>();

  const load = useCallback(() => api.archived().then(setList).catch(fail), [fail]);
  useEffect(() => void load(), [load]);

  const restore = (a: Archived) =>
    api
      .unarchive(a.id)
      .then(load)
      .then(() => toast({ text: texts().archive.restored(a.title || texts().common.untitled) }))
      .catch((e) => fail(e, texts().archive.restoreFailed));

  return (
    <main className="shell">
      <header className="top">
        <h1>{t.sidebar.archived}</h1>
        <span className="meta">{list?.length ? t.archive.tasks(list.length) : ""}</span>
      </header>
      <div style={{ flex: 1, overflow: "auto", padding: "16px 20px", display: "flex", flexDirection: "column", gap: 8 }}>
        {!list && <Skeleton rows={4} />}
        {list?.length === 0 && (
          <div className="empty" style={{ border: 0, margin: "auto" }}>
            <Filo pose="idle" scale={2} />
            <span>{t.archive.empty}</span>
          </div>
        )}
        {list?.map((a) => (
          <div key={a.id} className="botcard" style={{ flex: "none" }} onContextMenu={(e) => showMenu(e, archivedMenu(() => restore(a)))}>
            <Avatar bot={a.bot} />
            <div style={{ minWidth: 0, flex: 1, display: "flex", flexDirection: "column" }}>
              <span className="ell" style={{ fontWeight: 600 }}>{a.title || t.common.untitled}</span>
              <span className="meta ell">
                {a.bot ?? a.kind} · {pname(a.project)}{a.branch && ` · ${a.branch}`}
                {a.worktree && !a.worktree_exists && ` · ${t.archive.worktreeRemoved}`}
              </span>
            </div>
            <span className="meta">{a.created_at ? new Date(a.created_at).toLocaleDateString(locale(), { dateStyle: "medium" }) : ""}</span>
            <button className="btn sm" onClick={() => restore(a)}>{t.archive.restore}</button>
          </div>
        ))}
      </div>
    </main>
  );
}
