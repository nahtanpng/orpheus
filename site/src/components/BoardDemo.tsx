import { useEffect, useState } from "react";
import cat from "../assets/avatars/cat.svg";
import fox from "../assets/avatars/fox.svg";
import frog from "../assets/avatars/frog.svg";
import owl from "../assets/avatars/owl.svg";
import type { Copy } from "../i18n";
import { useReducedMotion, useSeen, useTick } from "../motion";
import { Filo } from "./Filo";
import { Reveal } from "./Reveal";
import { WRAP } from "./ui";

// Where the fox's card goes after each answer.
type Phase = "ask" | "run" | "done" | "deny";
type Column = keyof Copy["board"]["columns"];

const COLUMN_OF: Record<Phase, Column> = { ask: "turn", run: "work", done: "done", deny: "idle" };
const COLUMNS: { id: Column; dot: string; label: string }[] = [
  { id: "turn", dot: "bg-turn", label: "text-turn" },
  { id: "work", dot: "bg-text", label: "text-text" },
  { id: "done", dot: "bg-done", label: "text-text" },
  { id: "idle", dot: "border-[1.5px] border-faint", label: "text-muted" },
];

interface Task {
  who: string;
  img: string;
  project: string;
  title: string;
  note: string;
  branch: string;
  asking?: boolean;
}

export function BoardDemo({ t }: { t: Copy }) {
  const [phase, setPhase] = useState<Phase>("ask");

  useEffect(() => {
    if (phase !== "run") return;
    const timer = setTimeout(() => setPhase("done"), 2600);
    return () => clearTimeout(timer);
  }, [phase]);

  const [ref, seen] = useSeen<HTMLDivElement>();
  const reduced = useReducedMotion();
  const seconds = useTick(1000, seen && !reduced);

  const b = t.board;
  const tasks: Record<Column, Task[]> = {
    turn: [],
    work: [{ who: "reviewer", img: owl, project: "weather-cli", branch: "cache-forecast", ...b.owl }],
    done: [{ who: "claude", img: frog, project: "recipe-box", branch: "issue-12-print-layout", ...b.frog }],
    idle: [{ who: "codex", img: cat, project: "weather-cli", branch: "document-flags", ...b.cat }],
  };
  tasks[COLUMN_OF[phase]].unshift({
    who: "dev",
    img: fox,
    project: "recipe-box",
    branch: "add-recipe-search",
    title: b.fox.title,
    note: b.fox[phase],
    asking: phase === "ask",
  });

  return (
    <section id="board" className={`${WRAP} flex flex-col gap-4 pt-24`}>
      <Filo name={b.mascot} text={b.says[phase]}>
      <Reveal>
      <div ref={ref} className="overflow-hidden rounded-2xl border border-line bg-s1">
        <div className="flex flex-wrap items-center gap-3 border-b border-line px-5 py-3.5">
          <span className="text-lg font-semibold">{b.name}</span>
          <span aria-live="polite" className="font-mono text-xs text-faint">
            {b.summary(tasks.turn.length)}
          </span>
          <button type="button" onClick={() => setPhase("ask")} className="ml-auto min-h-11 rounded-lg border border-line bg-s2 px-3.5 text-[13px] text-muted hover:text-text">
            {b.restart}
          </button>
        </div>
        <div className="grid min-h-[380px] grid-cols-[repeat(auto-fit,minmax(min(100%,220px),1fr))] content-start gap-3 p-4">
          {COLUMNS.map((column) => (
            <div key={column.id} className="flex flex-col gap-2.5">
              <div className="flex items-center gap-2 text-sm font-semibold">
                <span className={`size-2 flex-none rounded-full ${column.dot}`} />
                <span className={column.label}>{b.columns[column.id]}</span>
                <span className="font-mono text-xs font-normal text-faint">{tasks[column.id].length}</span>
              </div>
              {tasks[column.id].map((task) => (
                <div
                  key={task.branch}
                  className={`slide flex flex-col gap-2.5 rounded-xl border bg-s2 p-3.5 ${task.asking ? "asking border-turn" : "border-line"}`}
                >
                  <div className="flex items-center gap-2.5">
                    <img src={task.img} alt="" className="size-8 [image-rendering:pixelated]" />
                    <div className="flex flex-col font-mono text-xs">
                      <span>{task.who}</span>
                      <span className="text-faint">{task.project}</span>
                    </div>
                  </div>
                  <p className="text-[15px] leading-snug font-semibold">{task.title}</p>
                  <p className="flex items-center gap-2 text-[13px] text-muted">
                    {column.id === "work" && <span className="spinner" />}
                    {task.note}
                    {column.id === "work" && <span className="ml-auto font-mono text-[11px] text-faint">{seconds}s</span>}
                  </p>
                  {task.asking && (
                    <>
                      <code className="block rounded-md border border-line bg-sunken px-2.5 py-2 font-mono text-xs text-code">npm install minisearch</code>
                      <div className="flex gap-2">
                        <button type="button" onClick={() => setPhase("run")} className="min-h-11 flex-1 rounded-lg bg-turn font-semibold text-turn-ink">
                          {b.allow}
                        </button>
                        <button type="button" onClick={() => setPhase("deny")} className="min-h-11 flex-1 rounded-lg border border-line2 bg-s3">
                          {b.deny}
                        </button>
                      </div>
                    </>
                  )}
                  <p className="border-t border-line pt-2 font-mono text-[11px] text-faint">{task.branch}</p>
                </div>
              ))}
            </div>
          ))}
        </div>
      </div>
      </Reveal>
      </Filo>
      <p className="text-center font-mono text-xs text-faint">{b.note}</p>
    </section>
  );
}
