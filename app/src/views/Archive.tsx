import { useCallback, useEffect, useState } from "react";
import { Avatar, Filo } from "../components/Sprite";
import { api, type Archived } from "../lib/ipc";
import { useApp } from "../store/app";
import { baseName } from "../store/board";

export function ArchiveView() {
  const { fail, toast } = useApp.getState();
  const [list, setList] = useState<Archived[]>();

  const load = useCallback(() => api.archived().then(setList).catch(fail), [fail]);
  useEffect(() => void load(), [load]);

  const restore = (a: Archived) =>
    api
      .unarchive(a.id)
      .then(load)
      .then(() => toast({ text: `“${a.title || "untitled"}” is back on the board.` }))
      .catch((e) => fail(e, "Could not restore the task"));

  return (
    <main className="shell">
      <header className="top">
        <h1>Archived</h1>
        <span className="meta">{list?.length ? `${list.length} ${list.length === 1 ? "task" : "tasks"}` : ""}</span>
      </header>
      <div style={{ flex: 1, overflow: "auto", padding: "16px 20px", display: "flex", flexDirection: "column", gap: 8 }}>
        {list?.length === 0 && (
          <div className="empty" style={{ border: 0, margin: "auto" }}>
            <Filo pose="idle" scale={2} />
            <span>Nothing archived yet.</span>
          </div>
        )}
        {list?.map((a) => (
          <div key={a.id} className="botcard" style={{ flex: "none" }}>
            <Avatar bot={a.bot} />
            <div style={{ minWidth: 0, flex: 1, display: "flex", flexDirection: "column" }}>
              <span className="ell" style={{ fontWeight: 600 }}>{a.title || "untitled"}</span>
              <span className="meta ell">
                {a.bot ?? a.kind} · {baseName(a.project)}{a.branch && ` · ${a.branch}`}
                {a.worktree && !a.worktree_exists && " · worktree removed"}
              </span>
            </div>
            <span className="meta">{a.created_at ? new Date(a.created_at).toLocaleDateString("en-US", { dateStyle: "medium" }) : ""}</span>
            <button className="btn sm" onClick={() => restore(a)}>Restore</button>
          </div>
        ))}
      </div>
    </main>
  );
}
