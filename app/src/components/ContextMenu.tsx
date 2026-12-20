import { useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { type MenuItem, placeMenu, tidy } from "../lib/menu";
import { useApp } from "../store/app";
import { ConfirmDialog } from "./ConfirmDialog";
import { RenameProject } from "./RenameProject";

/** Opens the context menu at the mouse. Use it as `onContextMenu={(e) => showMenu(e, items)}`. */
export function showMenu(e: Pick<MouseEvent, "preventDefault" | "stopPropagation" | "clientX" | "clientY">, items: MenuItem[]) {
  const shown = tidy(items);
  // Without items the native menu (copy, inspect) is better than an empty box.
  if (!shown.length) return;
  e.preventDefault();
  e.stopPropagation();
  useApp.setState({ menu: { x: e.clientX, y: e.clientY, items: shown } });
}

/** The menu and the confirmation it may ask for, one of each for the whole window. */
export function MenuHost() {
  const menu = useApp((s) => s.menu);
  const ask = useApp((s) => s.ask);
  const renaming = useApp((s) => s.renaming);
  const close = () => useApp.setState({ menu: null });
  const box = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState({ left: 0, top: 0 });

  useLayoutEffect(() => {
    if (!menu || !box.current) return;
    const { width, height } = box.current.getBoundingClientRect();
    setPlace(placeMenu(menu.x, menu.y, width, height, window.innerWidth, window.innerHeight));
    box.current.querySelector<HTMLElement>("[data-item]:not(:disabled)")?.focus();
    const outside = (e: PointerEvent) => !box.current?.contains(e.target as Node) && close();
    const leave = () => close();
    document.addEventListener("pointerdown", outside, true);
    window.addEventListener("blur", leave);
    window.addEventListener("resize", leave);
    window.addEventListener("scroll", leave, true);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      window.removeEventListener("blur", leave);
      window.removeEventListener("resize", leave);
      window.removeEventListener("scroll", leave, true);
    };
  }, [menu]);

  return (
    <>
      {menu &&
        createPortal(
          <div
            ref={box}
            className="pop ctxmenu"
            role="menu"
            style={{ ...place, minWidth: 200 }}
            onContextMenu={(e) => e.preventDefault()}
            onKeyDown={(e) => {
              const items = [...(box.current?.querySelectorAll<HTMLElement>("[data-item]:not(:disabled)") ?? [])];
              const at = items.indexOf(document.activeElement as HTMLElement);
              if (e.key === "Escape") close();
              else if (e.key === "ArrowDown") items[(at + 1) % items.length]?.focus();
              else if (e.key === "ArrowUp") items[(at - 1 + items.length) % items.length]?.focus();
              else if (e.key === "Tab") close();
              else return;
              e.preventDefault();
              e.stopPropagation();
            }}
          >
            <div className="popbody">
              {menu.items.map((item, i) =>
                "separator" in item ? (
                  <hr key={i} />
                ) : (
                  <button
                    key={i}
                    type="button"
                    role="menuitem"
                    data-item
                    className={`item ${item.danger ? "danger" : ""}`}
                    disabled={item.disabled}
                    onClick={() => (close(), item.run())}
                  >
                    {item.label}
                  </button>
                ),
              )}
            </div>
          </div>,
          document.body,
        )}
      {renaming && <RenameProject project={renaming} onClose={() => useApp.setState({ renaming: null })} />}
      {ask && (
        <ConfirmDialog
          title={ask.title}
          hint={ask.hint}
          action={ask.action}
          onClose={() => useApp.setState({ ask: null })}
          onConfirm={() => (useApp.setState({ ask: null }), ask.run())}
        />
      )}
    </>
  );
}
