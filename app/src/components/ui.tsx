import { X } from "lucide-react";
import { type ReactNode, useEffect, useRef } from "react";
import type { Message } from "../lib/ipc";
import { locale } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import type { ColumnId } from "../store/board";
import { Avatar, Filo } from "./Sprite";

export const Dot = ({ column }: { column: ColumnId }) => <span className={`dot ${column}`} />;

/** Dialog over the screen. Esc closes; Ctrl+Enter confirms. */
export function Dialog(props: {
  label: string;
  width: number;
  top?: number;
  onClose: () => void;
  onConfirm?: () => void;
  children: ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!box.current?.contains(document.activeElement)) box.current?.focus();
  }, []);
  return (
    <div className="scrim" style={{ paddingTop: props.top ?? 96 }}>
      <div
        ref={box}
        tabIndex={-1}
        className="dialog"
        role="dialog"
        aria-modal="true"
        aria-label={props.label}
        style={{ width: props.width, maxHeight: "calc(100% - 48px)", overflowY: "auto" }}
        onKeyDown={(e) => {
          if (e.key === "Escape") props.onClose();
          else if (e.key === "Enter" && e.ctrlKey) props.onConfirm?.();
          else return;
          e.preventDefault();
          e.stopPropagation();
        }}
      >
        {props.children}
      </div>
    </div>
  );
}

export function CloseButton({ onClick }: { onClick: () => void }) {
  const t = useT();
  return (
    <button type="button" className="btn sm ghost" onClick={onClick}>
      {t.common.close}<span className="kbd">Esc</span>
    </button>
  );
}

export function Toasts() {
  const t = useT();
  const toasts = useApp((s) => s.toasts);
  const dismiss = useApp((s) => s.dismiss);
  if (toasts.length === 0) return null;
  const errors = toasts.filter((toast) => toast.error);
  const info = toasts.find((toast) => !toast.error);
  return (
    <div className="toasts">
      {info && (
        <div className="toast" role="status">
          <span>{info.text}</span>
          {info.undo && (
            <button className="btn sm" onClick={() => (info.undo!(), dismiss(info.id))}>
              {t.common.undo}
            </button>
          )}
          <button className="btn sm ghost" aria-label={t.common.dismissNotice} onClick={() => dismiss(info.id)}>
            <X size={14} />
          </button>
        </div>
      )}
      {errors.map((toast) => (
        <div key={toast.id} className="etoast" role="alert">
          <div style={{ minWidth: 0, flex: 1 }}>
            <strong>{toast.text}</strong>
            {(toast.count ?? 1) > 1 && <span className="meta"> ×{toast.count}</span>}
            {toast.detail && (
              <details style={{ marginTop: 6 }}>
                <summary className="meta" style={{ cursor: "pointer" }}>{t.common.details}</summary>
                <pre className="cmd" style={{ marginTop: 8, maxHeight: 160, overflow: "auto" }}>{toast.detail}</pre>
                <button className="btn sm" style={{ marginTop: 10 }} onClick={() => void navigator.clipboard.writeText(toast.detail ?? "")}>
                  {t.common.copyDetails}
                </button>
              </details>
            )}
          </div>
          <button className="btn sm ghost" aria-label={t.common.dismissNotice} onClick={() => dismiss(toast.id)}>
            <X size={14} />
          </button>
        </div>
      ))}
    </div>
  );
}

const botOf = (name: string) => (name.startsWith("bot:") ? name.slice(4) : null);
const short = (name: string) => botOf(name) ?? name;

export function Thread({ messages }: { messages: Message[] }) {
  const t = useT();
  if (messages.length === 0) {
    return (
      <div className="empty" style={{ border: 0 }}>
        <Filo pose="idle" scale={2} />
        <span>{t.common.noConversations}</span>
      </div>
    );
  }
  return (
    <>
      {messages.map((m) => (
        <div key={m.id} className="row" style={{ alignItems: "flex-start", gap: 10 }}>
          <Avatar bot={botOf(m.from_name)} />
          <div style={{ minWidth: 0, display: "flex", flexDirection: "column", gap: 2 }}>
            <span className="row meta" style={{ gap: 6 }}>
              <span style={{ color: "var(--text)", fontWeight: 500 }}>{short(m.from_name)}</span>→ {short(m.to_name)}
              <span style={{ marginLeft: "auto" }}>
                {new Date(m.created_at).toLocaleTimeString(locale(), { hour: "2-digit", minute: "2-digit" })}
              </span>
            </span>
            <span className="muted clamp3" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>
              {m.subject ? `${m.subject}: ${m.body}` : m.body}
            </span>
          </div>
        </div>
      ))}
    </>
  );
}
