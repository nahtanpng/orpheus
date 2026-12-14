import { getCurrentWebview } from "@tauri-apps/api/webview";
import { type ClipboardEvent, type RefObject, useCallback, useEffect, useRef, useState } from "react";
import { useApp } from "../store/app";
import { insertPaths } from "../store/board";
import { api } from "./ipc";

/**
 * Writes the path of dropped files and pasted images into a text field, where
 * the cursor is. `over` says files are being dragged over the window.
 */
export function useFileDrop(
  field: RefObject<HTMLTextAreaElement | HTMLInputElement | null>,
  change: (next: (text: string) => string) => void,
  active = true,
) {
  const [over, setOver] = useState(false);
  const latest = useRef(change);
  latest.current = change;

  const insert = useCallback(
    (paths: string[]) => {
      const at = field.current?.selectionStart;
      latest.current((text) => insertPaths(text, at ?? text.length, paths));
      field.current?.focus();
    },
    [field],
  );

  useEffect(() => {
    if (!active) return;
    let stop: (() => void) | undefined;
    let stale = false;
    void getCurrentWebview()
      .onDragDropEvent(({ payload }) => {
        setOver(payload.type === "enter" || payload.type === "over");
        if (payload.type === "drop" && payload.paths.length) insert(payload.paths);
      })
      .then((unlisten) => (stale ? unlisten() : (stop = unlisten)));
    return () => {
      stale = true;
      stop?.();
      setOver(false);
    };
  }, [active, insert]);

  const onPaste = (e: ClipboardEvent) => {
    const images = [...e.clipboardData.items].filter((i) => i.type.startsWith("image/")).map((i) => i.getAsFile()).filter((f) => f !== null);
    if (!images.length) return;
    e.preventDefault();
    Promise.all(images.map(async (f) => api.saveAttachment(new Uint8Array(await f.arrayBuffer()), f.type.slice("image/".length))))
      .then(insert)
      .catch((err) => useApp.getState().fail(err, "The image was not attached"));
  };

  return { over, onPaste };
}
