import { FitAddon } from "@xterm/addon-fit";
import { Terminal as XTerm } from "@xterm/xterm";
import { useEffect, useRef } from "react";
import { api } from "../lib/ipc";
import { useApp } from "../store/app";

export function Terminal({ id }: { id: string }) {
  const box = useRef<HTMLDivElement>(null);
  const fail = useApp((s) => s.fail);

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
      .then(() => term.focus())
      .catch(() => term.write("\r\n\x1b[2magent exited\x1b[0m\r\n"));

    const observer = new ResizeObserver(() => {
      fit.fit();
      api.resize(id, term.cols, term.rows).catch(() => {});
    });
    observer.observe(box.current!);

    dispose = () => {
      closed = true;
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
  }, [id, fail]);

  return (
    <div className="xterm-box">
      <div ref={box} />
    </div>
  );
}
