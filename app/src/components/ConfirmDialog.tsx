import type { ReactNode } from "react";
import { useT } from "../i18n/useT";
import { CloseButton, Dialog } from "./ui";

/**
 * Asks before something that can't be undone. The same dialog everywhere: what is
 * about to happen as the title, why it matters under it, then Cancel and the action.
 * Ctrl+Enter confirms, as in the other dialogs.
 */
export function ConfirmDialog(props: {
  title: string;
  hint?: string;
  /** What the action is called on its button. */
  action: string;
  /** For a dialog whose button is not destructive. */
  plain?: boolean;
  busy?: boolean;
  onConfirm: () => void;
  onClose: () => void;
  children?: ReactNode;
}) {
  const t = useT();
  return (
    <Dialog label={props.title} width={480} top={160} onClose={props.onClose} onConfirm={props.busy ? undefined : props.onConfirm}>
      <div className="dhead">
        <div style={{ minWidth: 0, flex: 1 }}>
          <h2>{props.title}</h2>
          {props.hint && <span className="muted" style={{ fontSize: 13 }}>{props.hint}</span>}
        </div>
        <CloseButton onClick={props.onClose} />
      </div>
      {props.children && <div className="dbody">{props.children}</div>}
      <div className="dfoot">
        <button className="btn ghost" onClick={props.onClose}>{t.common.cancel}</button>
        <button className={props.plain ? "btn white" : "btn danger solid"} disabled={props.busy} onClick={props.onConfirm}>{props.action}</button>
      </div>
    </Dialog>
  );
}
