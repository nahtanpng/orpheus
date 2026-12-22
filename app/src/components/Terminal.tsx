import { FitAddon } from "@xterm/addon-fit";
import { Terminal as XTerm } from "@xterm/xterm";
import { type ClipboardEvent, type RefObject, useEffect, useRef } from "react";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { api } from "../lib/ipc";
import { takePastedImages, useDroppedPaths } from "../lib/useFileDrop";
import { useApp } from "../store/app";
import { insertPaths } from "../store/board";

export function Terminal({ id, handle, drops, agentKeys, hidden, autoFocus = true, onGone }: {
  id: string;
  /** Filled with the terminal while it is on screen. */
  handle: RefObject<XTerm | null>;
  /** Takes dropped files. */
  drops: boolean;
  /** An agent's prompt: Ctrl V pastes, so that images arrive as paths. A shell keeps the key. */
  agentKeys: boolean;
  /** Covered by the panel or the chat: it must not take the focus. */
  hidden: boolean;
  /** Takes the focus once it is attached. */
  autoFocus?: boolean;
  /** There is no terminal to show: the process ended with a previous daemon. */
  onGone?: () => void;
}) {
  const t = useT();
  const box = useRef<HTMLDivElement>(null);
  const fail = useApp((s) => s.fail);
  const covered = useRef(hidden);
  covered.current = hidden || !autoFocus;
  const gone = useRef(onGone);
  gone.current = onGone;

  // The paths go where the cursor is; nothing is sent.
  const insert = (paths: string[]) => {
    handle.current?.paste(insertPaths("", 0, paths));
    handle.current?.focus();
  };
  const over = useDroppedPaths(insert, drops);
  // Captured, because xterm stops the event on its own text area.
  const onPaste = (e: ClipboardEvent) => {
    if (takePastedImages(e, insert)) e.stopPropagation();
  };

  useEffect(() => {
    let dispose = () => {};
    let cancelled = false;
    // xterm measures the cell on open: the fonts must be loaded.
    const fonts = Promise.all([
      document.fonts.load('13px "JetBrains Mono"', "a"),
      document.fonts.load('13px "IBM Plex Mono"', "─▌"),
    ]);
    const start = () => {
    const css = getComputedStyle(document.documentElement);
    const token = (name: string) => css.getPropertyValue(name).trim();
    const term = new XTerm({
      cursorBlink: true,
      fontFamily: token("--font-mono"),
      fontSize: 13,
      scrollback: 5000,
      theme: {
        background: token("--sunken"),
        foreground: token("--code"),
        cursor: token("--text"),
        selectionBackground: "#ffffff33",
        red: token("--del"),
        green: token("--done"),
      },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(box.current!);
    fit.fit();
    // Returning false leaves the key to the browser, which then pastes.
    if (agentKeys) {
      term.attachCustomKeyEventHandler((e) => !(e.ctrlKey && !e.shiftKey && !e.altKey && !e.metaKey && e.key.toLowerCase() === "v"));
    }
    handle.current = term;

    // The replayed buffer contains old terminal queries; xterm's replies
    // to them must not go back to the process.
    let replaying = true;
    let first = true;
    let closed = false;
    term.onData((data) => {
      if (!replaying) api.input(id, data).catch(fail);
    });

    const attached = api.attach(id, (data) => {
        if (closed) return;
        if (first) {
          first = false;
          term.write(data, () => {
            replaying = false;
          });
        } else {
          term.write(data);
        }
      });
    attached
      // Resize and back again so the TUI redraws the whole screen.
      .then(() => api.resize(id, term.cols, term.rows - 1))
      .then(() => api.resize(id, term.cols, term.rows))
      .then(() => !covered.current && term.focus())
      .catch(() => {
        if (closed) return;
        term.write(`\r\n\x1b[2m${texts().terminal.exited}\x1b[0m\r\n`);
        gone.current?.();
      });

    let size = `${term.cols}x${term.rows}`;
    const observer = new ResizeObserver(() => {
      fit.fit();
      // Dragging the divider changes pixels far more often than cells.
      if (size === `${term.cols}x${term.rows}`) return;
      size = `${term.cols}x${term.rows}`;
      api.resize(id, term.cols, term.rows).catch(() => {});
    });
    observer.observe(box.current!);

    dispose = () => {
      closed = true;
      handle.current = null;
      observer.disconnect();
      attached.then(api.detach).catch(() => {});
      term.dispose();
    };
    };
    void fonts.then(() => !cancelled && start());
    return () => {
      cancelled = true;
      dispose();
    };
  }, [id, fail, handle, agentKeys]);

  return (
    <div className="xterm-box" onPasteCapture={onPaste}>
      <div ref={box} />
      {over && (
        <div className="dropzone">
          <div style={{ textAlign: "center" }}>
            <strong className="u-bold">{t.terminal.drop}</strong>
            <div className="meta">{agentKeys ? t.terminal.dropHint : t.terminal.shellDropHint}</div>
          </div>
        </div>
      )}
    </div>
  );
}
