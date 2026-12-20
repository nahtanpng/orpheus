import { X } from "lucide-react";
import { type CSSProperties, type KeyboardEvent, type ReactNode, useEffect, useId, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { wrapFocus } from "../lib/focus";
import type { Message } from "../lib/ipc";
import { locale } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import type { ColumnId } from "../store/board";
import { Avatar, Filo } from "./Sprite";

export const Dot = ({ column }: { column: ColumnId }) => <span className={`dot ${column}`} />;

const FOCUSABLE = 'a[href],button:not([disabled]),textarea:not([disabled]),input:not([disabled]),select:not([disabled]),[tabindex]:not([tabindex="-1"])';

/** The dialogs that are open, the last one on top. */
const openDialogs: symbol[] = [];

/** While a dialog is open, what is behind it can't be reached by mouse, Tab or a screen reader. */
function setBackgroundInert(on: boolean) {
  const root = document.getElementById("root");
  if (!root) return;
  root.toggleAttribute("inert", on);
}

/**
 * Dialog over the whole window. Esc closes; Ctrl+Enter confirms. Focus stays inside
 * until it closes, then goes back to where it was.
 */
export function Dialog(props: {
  label: string;
  width: number;
  top?: number;
  onClose: () => void;
  onConfirm?: () => void;
  children: ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [from] = useState(() => document.activeElement);
  const close = useRef(props.onClose);
  close.current = props.onClose;
  useEffect(() => {
    if (!box.current?.contains(document.activeElement)) box.current?.focus();
    const me = Symbol("dialog");
    openDialogs.push(me);
    setBackgroundInert(true);
    // Focus can be lost (a click on the backdrop); Esc must still work then.
    const lost = (e: globalThis.KeyboardEvent) => {
      const target = e.target;
      const nowhere = target === document.body || target === document.documentElement;
      if (e.key === "Escape" && nowhere && openDialogs[openDialogs.length - 1] === me) {
        e.preventDefault();
        close.current();
      }
    };
    document.addEventListener("keydown", lost);
    return () => {
      document.removeEventListener("keydown", lost);
      openDialogs.splice(openDialogs.indexOf(me), 1);
      setBackgroundInert(openDialogs.length > 0);
      if (openDialogs.length === 0 && from instanceof HTMLElement && from.isConnected && (document.activeElement === document.body || !document.activeElement)) {
        from.focus();
      }
    };
  }, [from]);

  const trap = (e: KeyboardEvent<HTMLDivElement>) => {
    const root = box.current;
    if (!root) return;
    const items = [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => el.offsetParent !== null || el === document.activeElement);
    const next = wrapFocus(items.length, items.indexOf(document.activeElement as HTMLElement), e.shiftKey);
    if (next !== null) {
      items[next].focus();
      e.preventDefault();
    } else if (items.length === 0) {
      e.preventDefault();
    }
  };

  return createPortal(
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
          if (e.key === "Tab") return trap(e);
          if (e.key === "Escape") props.onClose();
          else if (e.key === "Enter" && e.ctrlKey) props.onConfirm?.();
          else return;
          e.preventDefault();
          e.stopPropagation();
        }}
      >
        {props.children}
      </div>
    </div>,
    document.body,
  );
}

<<<<<<< HEAD
/**
 * A form line: its name over what is filled in. The name labels the group, so a
 * screen reader reads it with the input, or with the buttons when the choice is a set.
 */
export function Field({ label, children }: { label: string; children: ReactNode }) {
  const id = useId();
  return (
    <div role="group" aria-labelledby={id} style={{ display: "flex", flexDirection: "column", gap: 6 }}>
      <span id={id} className="lbl">{label}</span>
      {children}
=======
/** Grey bars where a list will be while it loads, so the page does not jump when it arrives. */
export function Skeleton({ rows = 3, height = 56 }: { rows?: number; height?: number }) {
  const t = useT();
  return (
    <div role="status" aria-label={t.common.loading} style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      {Array.from({ length: rows }, (_, i) => (
        <div key={i} className="skeleton" style={{ height }} />
      ))}
>>>>>>> origin/develop
    </div>
  );
}

<<<<<<< HEAD
=======
/**
 * An on/off button with a switch drawn in it. `look="chip"` is the flat chip of
 * the New task line; the default is the outlined button used in forms.
 */
export function Switch(props: {
  on: boolean;
  onClick: () => void;
  children?: ReactNode;
  /** Names the switch when it has no text of its own. */
  label?: string;
  title?: string;
  look?: "button" | "chip";
  className?: string;
  style?: CSSProperties;
}) {
  const chip = props.look === "chip";
  const state = chip ? (props.on ? "checked" : "") : props.on ? "on" : "";
  return (
    <button
      type="button"
      className={`${chip ? "pick" : "opt"} ${state} ${props.className ?? ""}`.trim()}
      style={props.style}
      role="switch"
      aria-checked={props.on}
      aria-label={props.label}
      title={props.title}
      onClick={props.onClick}
    >
      <span className="sw" aria-hidden />
      {props.children}
    </button>
  );
}

>>>>>>> origin/develop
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
  // Outside the page, which a dialog makes inert: an error from a dialog must stay clickable.
  return createPortal(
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
          <div className="u-grow">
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
    </div>,
    document.body,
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
              <span className="u-push">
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
