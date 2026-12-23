import { LayoutGrid, Maximize2, Minus, Plus } from "lucide-react";
import { type MouseEvent, type PointerEvent, type RefObject, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { useT } from "../i18n/useT";
import type { Agent } from "../lib/ipc";
import { useNow } from "../lib/useNow";
import { useProjectName } from "../lib/useProjectName";
import { columnOf, elapsed } from "../store/board";
import {
  agentsIn, type Branch, type Camera, CARD, curve, fit, layout, loadPositions, type Point, type Positions, prune, reveal, savePositions, wheelFactor, zoomAt,
} from "../store/orchestration";
import { AgentAvatar } from "./AgentAvatar";
import { Dot } from "./ui";

/** Pixels on screen before a press on a card or on the background is a drag. */
const DRAG = 5;
const DOTS = 24;

interface Grab {
  /** The card being dragged; without one, the canvas is. */
  id: string | undefined;
  /** Where the pointer went down, and where the card or the camera was. */
  pointer: Point;
  from: Point;
  far: boolean;
}

export function OrchestrationCanvas({ trees, selected, known, remember, cards, onOpen, onMenu }: {
  trees: Branch[];
  selected: string | undefined;
  /** Every agent there is, once they are loaded: the places of the others are forgotten. */
  known: Record<string, Agent> | null;
  /** Reads and saves the places of the moved cards. */
  remember: boolean;
  /** Filled with the cards on screen, by agent. */
  cards: RefObject<Map<string, HTMLElement>>;
  onOpen: (id: string) => void;
  onMenu: (e: MouseEvent, agent: Agent) => void;
}) {
  const t = useT();
  const now = useNow(5000);
  const view = useRef<HTMLDivElement>(null);
  const world = useRef<HTMLDivElement>(null);
  const [moved, setMoved] = useState<Positions>(() => (remember ? loadPositions() : {}));
  const { positions, edges, bounds } = useMemo(() => layout(trees, moved), [trees, moved]);

  // The camera is written straight to the page, so that panning does not render the cards again.
  const camera = useRef<Camera>({ scale: 1, x: 0, y: 0 });
  /** The user chose what to look at: nothing else moves the camera from then on. */
  const chosen = useRef(false);
  const look = (next: Camera) => {
    camera.current = next;
    world.current!.style.transform = `translate(${next.x}px,${next.y}px) scale(${next.scale})`;
    // Far away, the dots would melt into a grey sheet.
    const step = DOTS * next.scale * (next.scale < 0.4 ? 4 : next.scale < 0.75 ? 2 : 1);
    view.current!.style.backgroundSize = `${step}px ${step}px`;
    view.current!.style.backgroundPosition = `${next.x - step / 2}px ${next.y - step / 2}px`;
  };
  const fitAll = (box = bounds) => look(fit(view.current!.clientWidth, view.current!.clientHeight, box));

  const latest = useRef({ fitAll, selected });
  latest.current = { fitAll, selected };
  // Beside an open sidebar the canvas stays as it was, and so it is found when that closes.
  const first = useRef(true);
  useLayoutEffect(() => {
    if (first.current || (!chosen.current && !selected)) fitAll();
    first.current = false;
  }, [bounds.x, bounds.y, bounds.w, bounds.h, selected]);
  useEffect(() => {
    const observer = new ResizeObserver(() => {
      if (!chosen.current && !latest.current.selected) latest.current.fitAll();
    });
    observer.observe(view.current!);
    // React listens to the wheel passively, and then the page can't be kept still.
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      if (!e.deltaY) return;
      const box = view.current!.getBoundingClientRect();
      chosen.current = true;
      look(zoomAt(camera.current, e.clientX - box.left, e.clientY - box.top, wheelFactor(e)));
    };
    const el = view.current!;
    el.addEventListener("wheel", wheel, { passive: false });
    return () => {
      observer.disconnect();
      el.removeEventListener("wheel", wheel);
    };
  }, []);

  const place = useRef(moved);
  const move = (next: Positions) => {
    place.current = next;
    setMoved(next);
  };
  useEffect(() => {
    if (!known) return;
    const kept = prune(moved, known);
    if (kept === moved) return;
    move(kept);
    if (remember) savePositions(kept);
  }, [known, moved, remember]);

  const grab = useRef<Grab | null>(null);
  /** The click that ends a drag opens nothing. */
  const dragged = useRef(false);
  const down = (e: PointerEvent) => {
    dragged.current = false;
    if (e.button !== 0) return;
    const id = (e.target as HTMLElement).closest<HTMLElement>("[data-agent]")?.dataset.agent;
    const { x, y } = id ? positions[id] : camera.current;
    grab.current = { id, pointer: { x: e.clientX, y: e.clientY }, from: { x, y }, far: false };
  };
  const drag = (e: PointerEvent<HTMLElement>) => {
    const g = grab.current;
    if (!g) return;
    // Released outside, before the drag began.
    if (!e.buttons) return void (grab.current = null);
    const x = e.clientX - g.pointer.x;
    const y = e.clientY - g.pointer.y;
    if (!g.far) {
      if (Math.hypot(x, y) < DRAG) return;
      g.far = true;
      dragged.current = true;
      chosen.current = true;
      // Only now: a captured press would click the canvas instead of the card.
      e.currentTarget.setPointerCapture(e.pointerId);
      e.currentTarget.dataset.dragging = "";
    }
    const { scale } = camera.current;
    if (g.id) move({ ...place.current, [g.id]: { x: g.from.x + x / scale, y: g.from.y + y / scale } });
    else look({ scale, x: g.from.x + x, y: g.from.y + y });
  };
  const drop = (e: PointerEvent<HTMLElement>) => {
    const g = grab.current;
    grab.current = null;
    delete e.currentTarget.dataset.dragging;
    if (g?.far && g.id && remember) savePositions(place.current);
  };

  const zoom = (factor: number) => {
    chosen.current = true;
    look(zoomAt(camera.current, view.current!.clientWidth / 2, view.current!.clientHeight / 2, factor));
  };
  const showAll = () => {
    chosen.current = false;
    fitAll();
  };
  const tidy = () => {
    chosen.current = false;
    move({});
    fitAll(layout(trees).bounds);
    if (remember) savePositions({});
  };
  const focused = (el: HTMLElement, id: string) => {
    // A mouse press already sees the card, and moving it away would lose the click. A
    // closing sidebar gives the focus back and must leave the canvas where it was.
    if (!el.matches(":focus-visible") || el.dataset.still !== undefined) return;
    const { clientWidth, clientHeight } = view.current!;
    const next = reveal(camera.current, clientWidth, clientHeight, positions[id]);
    if (next.x === camera.current.x && next.y === camera.current.y) return;
    chosen.current = true;
    look(next);
  };

  return (
    <div className="canvas">
      <div
        ref={view}
        className="canvas-view"
        onPointerDown={down}
        onPointerMove={drag}
        onPointerUp={drop}
        onPointerCancel={drop}
        onClickCapture={(e) => {
          // A key also clicks, with no detail, and is never the end of a drag.
          if (dragged.current && e.detail) e.stopPropagation();
        }}
      >
        <div ref={world} className="canvas-world">
          <svg className="canvas-links" aria-hidden>
            {edges.map((e) => <path key={e.to} className={e.kind} d={curve(positions[e.from], positions[e.to])} />)}
          </svg>
          {trees.flatMap((tree) =>
            agentsIn(tree).map((a) => (
              <Node
                key={a.id}
                agent={a}
                at={positions[a.id]}
                main={a === tree.agent}
                on={a.id === selected}
                now={now}
                hold={(el) => {
                  if (el) cards.current.set(a.id, el);
                  else cards.current.delete(a.id);
                }}
                onOpen={() => onOpen(a.id)}
                onMenu={(e) => onMenu(e, a)}
                onFocus={(el) => focused(el, a.id)}
              />
            )),
          )}
        </div>
      </div>
      <div className="canvas-tools" role="group" aria-label={t.office.zoom}>
        <button className="btn sm" aria-label={t.office.zoomIn} title={t.office.zoomIn} onClick={() => zoom(1.25)}><Plus size={14} /></button>
        <button className="btn sm" aria-label={t.office.zoomOut} title={t.office.zoomOut} onClick={() => zoom(0.8)}><Minus size={14} /></button>
        <button className="btn sm" aria-label={t.orchestration.fitAll} title={t.orchestration.fitAll} onClick={showAll}><Maximize2 size={14} /></button>
        <button className="btn sm" aria-label={t.orchestration.tidy} title={t.orchestration.tidy} disabled={!Object.keys(moved).length} onClick={tidy}><LayoutGrid size={14} /></button>
      </div>
    </div>
  );
}

function Node({ agent, at, main, on, now, hold, onOpen, onMenu, onFocus }: {
  agent: Agent;
  at: Point;
  main: boolean;
  /** Open in the sidebar. */
  on: boolean;
  now: number;
  hold: (el: HTMLElement | null) => void;
  onOpen: () => void;
  onMenu: (e: MouseEvent) => void;
  onFocus: (el: HTMLElement) => void;
}) {
  const t = useT();
  const pname = useProjectName();
  const column = columnOf(agent.state);
  const time = elapsed(agent.state_since, now);
  return (
    <button
      ref={hold}
      type="button"
      data-agent={agent.id}
      className={`node ${column === "turn" ? "turn" : ""} ${on ? "on" : ""}`}
      style={{ width: CARD.w, height: CARD.h, transform: `translate(${at.x}px,${at.y}px)` }}
      aria-pressed={on}
      title={agent.title}
      onClick={onOpen}
      onContextMenu={onMenu}
      onFocus={(e) => onFocus(e.currentTarget)}
    >
      <span className="row">
        <AgentAvatar agent={agent} />
        <span className="u-grow">
          <span className="mono ell" style={{ display: "block", fontSize: 13, fontWeight: 500 }}>{agent.bot ?? agent.kind}</span>
          <span className="meta ell" style={{ display: "block" }}>{pname(agent.project)}{agent.branch && ` · ${agent.branch}`}</span>
        </span>
        {main && <span className="tag">{t.orchestration.main}</span>}
      </span>
      <span className="title clamp">{agent.title || t.common.untitled}</span>
      <span className="row u-sm">
        <Dot column={column} />
        <span className={`ct-${column} ell`}>{agent.state === "exited" ? t.common.exited(agent.exit_code) : t.columns[column].title}</span>
        <span className="meta u-push u-nowrap">{column === "turn" ? t.time.ago(time) : time}</span>
      </span>
    </button>
  );
}
