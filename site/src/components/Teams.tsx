import cat from "../assets/avatars/cat.svg";
import fox from "../assets/avatars/fox.svg";
import frog from "../assets/avatars/frog.svg";
import owl from "../assets/avatars/owl.svg";
import type { Copy } from "../i18n";
import { useReducedMotion, useSeen, useTick } from "../motion";
import { Filo } from "./Filo";
import { Reveal } from "./Reveal";
import { Card, Section } from "./ui";

type State = "waiting" | "working" | "done";

function Node({ img, name, text, state, label }: { img: string; name: string; text: string; state: State; label?: string }) {
  const lit = { waiting: "border-line opacity-55", working: "border-faint", done: "border-done/60" }[state];
  return (
    <div className={`flex items-center gap-3 rounded-xl border bg-s2 px-4 py-3 transition duration-500 ${lit}`}>
      <img src={img} alt="" className="size-8 flex-none [image-rendering:pixelated]" />
      <div className="flex min-w-0 flex-col">
        <span className="font-mono text-[13px]">{name}</span>
        <span className="text-[13px] text-faint">{text}</span>
        {label && (
          <span className={`mt-1 flex items-center gap-1.5 font-mono text-[11px] ${state === "done" ? "text-done" : "text-muted"}`}>
            {state === "working" && <span className="spinner" />}
            {state === "done" && "✓"}
            {label}
          </span>
        )}
      </div>
    </div>
  );
}

const WORKERS = [owl, frog, cat];

// One loop: the task goes down (0), everyone works (1, 2), they finish one by
// one (3 to 5) and the coordinator wakes up (6, 7).
const FRAMES = 8;
const DONE_AT = [4, 3, 5];

export function Teams({ t }: { t: Copy }) {
  const { teams } = t;
  const [ref, seen] = useSeen<HTMLDivElement>();
  const reduced = useReducedMotion();
  const tick = useTick(900, seen && !reduced);
  const frame = reduced ? FRAMES - 1 : tick % FRAMES;
  const { work, done } = t.board.columns;
  const flowing = seen && !reduced;

  return (
    <Section id="teams" eyebrow={teams.eyebrow} title={teams.title} text={teams.text}>
      <Filo name={t.board.mascot} text={teams.says}>
      <Reveal>
        <div ref={ref} className="flex flex-col items-center rounded-2xl border border-line bg-s1 px-5 py-8">
          <Node img={fox} name={teams.coordinator[0]} text={teams.coordinator[1]} state={frame === 0 || frame >= 6 ? "working" : "waiting"} />
          <div className="relative h-7 w-px bg-line2">{flowing && frame === 0 && <span className="drop" />}</div>
          <div className="grid w-full grid-cols-[repeat(auto-fit,minmax(min(100%,220px),1fr))] gap-x-3 border-t border-line2">
            {teams.workers.map(([name, text], i) => {
              const state: State = frame === 0 ? "waiting" : frame >= DONE_AT[i] ? "done" : "working";
              return (
                <div key={i} className="flex flex-col items-center">
                  <div className="relative h-5 w-px bg-line2">{flowing && frame === 1 && <span className="drop" />}</div>
                  <div className="w-full pb-3">
                    <Node img={WORKERS[i]} name={name} text={text} state={state} label={state === "done" ? done : state === "working" ? work : "…"} />
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      </Reveal>
      </Filo>
      <div className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,300px),1fr))] gap-4">
        {teams.cards.map(([tag, title, text], i) => (
          <Reveal key={tag} delay={i * 120}>
            <Card tag={tag} title={title} text={text} />
          </Reveal>
        ))}
      </div>
    </Section>
  );
}
