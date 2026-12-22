import { type KeyboardEvent, type ReactNode, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

/** Distance kept from the edges of the window. */
const MARGIN = 8;

export interface MenuItem {
  label: string;
  icon?: ReactNode;
  run: () => void;
}

/**
 * A menu at a point of the window, with the keyboard on its first item. ↑↓ move,
 * Esc and Tab go back to where the focus was, and a click elsewhere closes it.
 * `[data-esc]` tells the views under it that Esc is not theirs.
 */
export function ContextMenu({ x, y, label, items, onClose }: { x: number; y: number; label: string; items: MenuItem[]; onClose: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState({ left: x, top: y });
  const latest = useRef(onClose);
  latest.current = onClose;

  useLayoutEffect(() => {
    const { width, height } = box.current!.getBoundingClientRect();
    setPlace({
      left: Math.max(MARGIN, Math.min(x, window.innerWidth - width - MARGIN)),
      top: Math.max(MARGIN, Math.min(y, window.innerHeight - height - MARGIN)),
    });
  }, [x, y]);

  const before = useRef(document.activeElement as HTMLElement | null);
  useEffect(() => {
    box.current?.querySelector<HTMLElement>("[role=menuitem]")?.focus();
    const close = () => latest.current();
    const outside = (e: PointerEvent) => !box.current?.contains(e.target as Node) && close();
    document.addEventListener("pointerdown", outside, true);
    window.addEventListener("wheel", close);
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("wheel", close);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
    };
  }, []);

  const keys = (e: KeyboardEvent) => {
    const all = [...box.current!.querySelectorAll<HTMLElement>("[role=menuitem]")];
    const at = all.indexOf(e.target as HTMLElement);
    if (e.key === "Escape" || e.key === "Tab") {
      onClose();
      before.current?.focus();
    } else if (e.key === "ArrowDown") all[(at + 1) % all.length].focus();
    else if (e.key === "ArrowUp") all[(at - 1 + all.length) % all.length].focus();
    else return;
    e.preventDefault();
    e.stopPropagation();
  };

  return createPortal(
    <div ref={box} className="pop menu" role="menu" aria-label={label} data-esc style={place} onKeyDown={keys} onContextMenu={(e) => e.preventDefault()}>
      <div className="popbody">
        {items.map((item) => (
          <button key={item.label} type="button" role="menuitem" className="item" onClick={() => (onClose(), item.run())}>
            {item.icon}
            <span className="name">{item.label}</span>
          </button>
        ))}
      </div>
    </div>,
    document.body,
  );
}
