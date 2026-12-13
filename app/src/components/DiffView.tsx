import { Fragment, useEffect, useMemo, useState } from "react";
import { useShallow } from "zustand/react/shallow";
import { api, type FileStat } from "../lib/ipc";
import { useApp } from "../store/app";
import { type Comment, formatReview, parsePatch, sameLine } from "../store/board";

const CLASS = { add: "a", del: "d", hunk: "h", context: "" };

export function DiffView({ id }: { id: string }) {
  const fail = useApp((s) => s.fail);
  const stamp = useApp((s) => `${s.agents[id]?.added}:${s.agents[id]?.removed}`);
  const [diff, setDiff] = useState<{ files: FileStat[]; patch: string }>();
  const [selected, setSelected] = useState<string>();
  /** The line being commented. */
  const [editing, setEditing] = useState<string>();
  const comments = useApp(useShallow((s) => s.reviews[id] ?? []));
  const comment = useApp((s) => s.comment);
  const parsed = useMemo(() => parsePatch(diff?.patch ?? ""), [diff]);

  useEffect(() => {
    let stale = false;
    Promise.all([api.diffStats(id), api.diffPatch(id)])
      .then(([files, patch]) => !stale && setDiff({ files, patch }))
      .catch((e) => fail(e, "Could not read the diff"));
    return () => {
      stale = true;
    };
  }, [id, stamp, fail]);

  if (!diff) return <p className="meta" style={{ padding: 16, flex: 1 }}>loading…</p>;
  if (diff.files.length === 0) return <p className="meta" style={{ padding: 16, flex: 1 }}>no changes</p>;
  const file = diff.files.find((f) => f.path === selected) ?? diff.files[0];

  return (
    <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
    <div style={{ flex: 1, minHeight: 0, display: "flex" }}>
      <div style={{ width: 260, flex: "none", borderRight: "1px solid var(--line)", padding: 8, display: "flex", flexDirection: "column", gap: 2, overflow: "auto" }}>
        {diff.files.map((f) => (
          <button key={f.path} title={f.path} className={`file ${f.path === file.path ? "on" : ""}`} style={{ flex: "none" }} onClick={() => (setSelected(f.path), setEditing(undefined))}>
            <span className="ell">{f.path}</span>
            <span style={{ marginLeft: "auto", whiteSpace: "nowrap" }}>
              <span style={{ color: "var(--done)" }}>+{f.added}</span> <span style={{ color: "var(--del)" }}>−{f.removed}</span>
            </span>
          </button>
        ))}
      </div>
      <div style={{ flex: 1, minWidth: 0, overflow: "auto", background: "var(--sunken)", padding: "8px 0" }}>
        <div className="meta" style={{ padding: "8px 16px 12px" }}>{file.path}</div>
        {(parsed.get(file.path) ?? []).map((line, i) => {
          if (line.kind === "hunk") {
            return (
              <div key={i} className="dl h">
                <span /><span /><span>{line.text}</span>
              </div>
            );
          }
          const removed = line.kind === "del";
          const at = { path: file.path, line: Number(removed ? line.old : line.new), removed };
          const note = comments.find((c) => sameLine(c, at));
          const key = `${removed}:${at.line}`;
          const open = editing === key;
          return (
            <Fragment key={key}>
              <div className={`dl ${CLASS[line.kind]}`}>
                <button className="gutter" aria-label={`Comment on line ${at.line}`} title="Comment on this line" onClick={() => setEditing(key)}>
                  <span>{line.old}</span>
                  <span>{line.new}</span>
                </button>
                <span className="code">{line.text}</span>
              </div>
              {open ? (
                <Editor
                  initial={note?.text ?? ""}
                  onCancel={() => setEditing(undefined)}
                  onSave={(text) => (comment(id, { ...at, code: line.text, text }), setEditing(undefined))}
                />
              ) : (
                note && (
                  <div className="note">
                    <span>{note.text}</span>
                    <div className="row">
                      <button className="btn sm ghost" onClick={() => setEditing(key)}>Edit</button>
                      <button className="btn sm ghost" onClick={() => comment(id, { ...note, text: "" })}>Delete</button>
                    </div>
                  </div>
                )
              )}
            </Fragment>
          );
        })}
      </div>
    </div>
    {comments.length > 0 && <Review id={id} comments={comments} />}
    </div>
  );
}

function Editor({ initial, onSave, onCancel }: { initial: string; onSave: (text: string) => void; onCancel: () => void }) {
  const [text, setText] = useState(initial);
  return (
    <div className="note">
      <textarea
        aria-label="Comment"
        className="field"
        autoFocus
        value={text}
        placeholder="What should change here?"
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Escape") onCancel();
          else if (e.key === "Enter" && e.ctrlKey) onSave(text);
          else return;
          e.preventDefault();
          e.stopPropagation();
        }}
      />
      <div className="row">
        <button className="btn sm white" onClick={() => onSave(text)}>Save<span className="kbd">Ctrl Enter</span></button>
        <button className="btn sm ghost" onClick={onCancel}>Cancel</button>
      </div>
    </div>
  );
}

/** Sends the pending comments to the agent as one instruction. */
function Review({ id, comments }: { id: string; comments: Comment[] }) {
  const state = useApp((s) => s.agents[id]?.state);
  const { fail, toast } = useApp.getState();
  const [busy, setBusy] = useState(false);
  // With a dialog open the text would be taken as its answer.
  const blocked = state === "exited" ? "Resume the agent to send them." : state === "needs_you" ? "Answer the agent's question first." : "";

  const clear = () => useApp.setState((s) => ({ reviews: { ...s.reviews, [id]: [] } }));

  const send = () => {
    setBusy(true);
    api
      .instruct(id, formatReview(comments))
      .then(() => {
        clear();
        toast({ text: "Comments sent to the agent." });
      })
      .catch((e) => fail(e, "The comments were not sent"))
      .finally(() => setBusy(false));
  };

  return (
    <div className="banner" style={{ borderBottom: 0, borderTop: "1px solid var(--line)" }}>
      <strong style={{ fontWeight: 600 }}>{comments.length} {comments.length === 1 ? "comment" : "comments"}</strong>
      {blocked && <span className="meta">{blocked}</span>}
      <span style={{ marginLeft: "auto" }} />
      <button className="btn sm ghost" onClick={clear}>Discard all</button>
      <button className="btn sm white" disabled={busy || !!blocked} onClick={send}>Send to agent</button>
    </div>
  );
}
