import { useEffect, useRef, useState } from "react";
import { lastTool, type Tool } from "../store/office";
import { api, type ChatCursor } from "./ipc";

const EVERY = 2000;

/** The last tool each of these Claude agents called, read from their transcripts. */
export function useLastTool(ids: string[]): Record<string, Tool | undefined> {
  const [tools, setTools] = useState<Record<string, Tool | undefined>>({});
  const cursors = useRef(new Map<string, ChatCursor | null>());
  const key = [...ids].sort().join("\n");

  useEffect(() => {
    if (!key) return;
    const watched = key.split("\n");
    let stale = false;
    let timer: ReturnType<typeof setTimeout>;
    const poll = async () => {
      if (!document.hidden) {
        await Promise.all(
          watched.map(async (id) => {
            try {
              const chat = await api.chat(id, cursors.current.get(id) ?? null, null);
              if (stale) return;
              cursors.current.set(id, chat.cursor);
              if (!chat.reset && !chat.entries.length) return;
              setTools((t) => ({ ...t, [id]: lastTool(chat.entries, chat.reset ? undefined : t[id]) }));
            } catch {
              // No transcript to read: the bot is shown as thinking.
            }
          }),
        );
      }
      if (!stale) timer = setTimeout(poll, EVERY);
    };
    void poll();
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [key]);

  return tools;
}
