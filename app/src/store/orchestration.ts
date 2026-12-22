// The orchestration canvas without React: who started whom, where each card
// goes, the camera and what is remembered.

import type { Agent, Message } from "../lib/ipc";
import type { View } from "./app";
import { MIN_PANEL } from "./panel";

export type LinkKind = "worker" | "message";

export interface Starter {
  id: string;
  kind: LinkKind;
}

/**
 * Who started the agent: its coordinator, or else the sender of the message that
 * created the session. The core stamps that message before it creates the session,
 * so one sent later, to an agent that already existed, is not a link.
 */
export function starterOf(agent: Agent, messages: Message[]): Starter | null {
  if (agent.parent) return { id: agent.parent, kind: "worker" };
  const first = messages.find((m) => m.to_agent === agent.id && m.created_at <= agent.created_at);
  return first ? { id: first.from_agent, kind: "message" } : null;
}

export interface Branch {
  agent: Agent;
  /** How its parent started it; null on a root. */
  link: LinkKind | null;
  children: Branch[];
}

/**
 * The orchestrations: every tree with a link, and coordinators still on their own.
 * The newest root comes first and children go by age, so no change of state moves a card.
 */
export function orchestrations(agents: Agent[], messages: Message[]): Branch[] {
  const byId = new Map(agents.map((a) => [a.id, a]));
  const received = new Map<string, Message[]>();
  for (const m of messages) {
    if (!byId.has(m.to_agent)) continue;
    const list = received.get(m.to_agent);
    if (list) list.push(m);
    else received.set(m.to_agent, [m]);
  }
  // A starter that is not loaded was archived: what it started becomes a root.
  const starters = new Map<string, Starter>();
  for (const a of agents) {
    const starter = starterOf(a, received.get(a.id) ?? []);
    if (starter && byId.has(starter.id)) starters.set(a.id, starter);
  }
  // A link that leads back to its own agent is dropped, or the tree would never end.
  for (const a of agents) {
    const seen = new Set<string>();
    let at = starters.get(a.id)?.id;
    while (at && at !== a.id && !seen.has(at)) {
      seen.add(at);
      at = starters.get(at)?.id;
    }
    if (at === a.id) starters.delete(a.id);
  }
  const children = new Map<string, Agent[]>();
  for (const a of agents) {
    const starter = starters.get(a.id);
    if (starter) children.set(starter.id, [...(children.get(starter.id) ?? []), a]);
  }
  const grow = (agent: Agent): Branch => ({
    agent,
    link: starters.get(agent.id)?.kind ?? null,
    children: (children.get(agent.id) ?? []).sort((a, b) => a.created_at - b.created_at || a.id.localeCompare(b.id)).map(grow),
  });
  return agents
    .filter((a) => !starters.has(a.id) && (a.coordinator || children.has(a.id)))
    .sort((a, b) => b.created_at - a.created_at || a.id.localeCompare(b.id))
    .map(grow);
}

/** A tree's agents, each one before what it started. */
export const agentsIn = (branch: Branch): Agent[] => [branch.agent, ...branch.children.flatMap(agentsIn)];

export const CARD = { w: 260, h: 120 };
const GAP = { column: 90, row: 28, tree: 72 };

export interface Point {
  x: number;
  y: number;
}

export type Positions = Record<string, Point>;

export interface Edge {
  from: string;
  to: string;
  kind: LinkKind;
}

export interface Box extends Point {
  w: number;
  h: number;
}

export interface Layout {
  positions: Positions;
  edges: Edge[];
  /** What holds every card. */
  bounds: Box;
}

/**
 * Roots on the left, what they started to the right, each parent centred on its
 * children. The trees stack up from the oldest, which stays at the bottom: a new
 * orchestration goes above the others without moving them. `moved` wins over the
 * automatic place.
 */
export function layout(trees: Branch[], moved: Positions = {}): Layout {
  const positions: Positions = {};
  const edges: Edge[] = [];
  /** Places a branch from `row` down and gives the row after it. */
  const place = (branch: Branch, depth: number, row: number, top: number): number => {
    let next = row;
    for (const child of branch.children) {
      edges.push({ from: branch.agent.id, to: child.agent.id, kind: child.link ?? "message" });
      next = place(child, depth + 1, next, top);
    }
    const kids = branch.children.map((c) => positions[c.agent.id].y);
    positions[branch.agent.id] = {
      x: depth * (CARD.w + GAP.column),
      y: kids.length ? (kids[0] + kids[kids.length - 1]) / 2 : top + row * (CARD.h + GAP.row),
    };
    return kids.length ? next : row + 1;
  };
  const rows = (branch: Branch): number => branch.children.reduce((n, c) => n + rows(c), 0) || 1;
  let bottom = 0;
  for (const tree of [...trees].reverse()) {
    const top = bottom - (rows(tree) * (CARD.h + GAP.row) - GAP.row);
    place(tree, 0, 0, top);
    bottom = top - GAP.tree;
  }
  for (const id of Object.keys(positions)) if (moved[id]) positions[id] = moved[id];
  return { positions, edges, bounds: boundsOf(Object.values(positions)) };
}

function boundsOf(points: Point[]): Box {
  if (!points.length) return { x: 0, y: 0, w: 0, h: 0 };
  const x = Math.min(...points.map((p) => p.x));
  const y = Math.min(...points.map((p) => p.y));
  return {
    x,
    y,
    w: Math.max(...points.map((p) => p.x)) + CARD.w - x,
    h: Math.max(...points.map((p) => p.y)) + CARD.h - y,
  };
}

/** The curve from a card's right edge to the left edge of the one it started. */
export function curve(from: Point, to: Point): string {
  const [x1, y1, x2, y2] = [from.x + CARD.w, from.y + CARD.h / 2, to.x, to.y + CARD.h / 2];
  const bend = Math.max(40, Math.abs(x2 - x1) / 2);
  return `M${x1} ${y1}C${x1 + bend} ${y1} ${x2 - bend} ${y2} ${x2} ${y2}`;
}

/** Where the canvas is drawn: `screen = world * scale + (x, y)`. */
export interface Camera extends Point {
  scale: number;
}

export const MIN_SCALE = 0.2;
export const MAX_SCALE = 2;
const PADDING = 40;

const clamp = (n: number, min: number, max: number) => Math.min(max, Math.max(min, n));

/** Everything in view, centred and never enlarged. What still does not fit shows its top left. */
export function fit(w: number, h: number, bounds: Box): Camera {
  const scale = clamp(Math.min((w - PADDING * 2) / (bounds.w || 1), (h - PADDING * 2) / (bounds.h || 1)), MIN_SCALE, 1);
  const start = (room: number, size: number) => Math.max(PADDING, (room - size * scale) / 2);
  return { scale, x: start(w, bounds.w) - bounds.x * scale, y: start(h, bounds.h) - bounds.y * scale };
}

/** Zooms by `factor`, keeping what is under (x, y) in its place. */
export function zoomAt(cam: Camera, x: number, y: number, factor: number): Camera {
  const scale = clamp(cam.scale * factor, MIN_SCALE, MAX_SCALE);
  const k = scale / cam.scale;
  return { scale, x: x - (x - cam.x) * k, y: y - (y - cam.y) * k };
}

/** The zoom of a wheel event: a mouse notch is one clear step, a trackpad's small deltas add up. */
export function wheelFactor(e: Pick<WheelEvent, "deltaY" | "deltaMode" | "ctrlKey">): number {
  const pixels = e.deltaY * (e.deltaMode === 1 ? 33 : e.deltaMode === 2 ? 400 : 1);
  // A pinch arrives as Ctrl and the wheel, with much smaller deltas.
  const small = e.ctrlKey && Math.abs(pixels) < 50;
  return Math.exp(-clamp(pixels, -150, 150) * (small ? 0.01 : 0.0018));
}

/** The camera moved just enough to show the whole card at `at`. */
export function reveal(cam: Camera, w: number, h: number, at: Point): Camera {
  const margin = 16;
  const shift = (start: number, size: number, room: number) =>
    start < margin ? margin - start : start + size > room - margin ? Math.max(margin - start, room - margin - start - size) : 0;
  return {
    ...cam,
    x: cam.x + shift(at.x * cam.scale + cam.x, CARD.w * cam.scale, w),
    y: cam.y + shift(at.y * cam.scale + cam.y, CARD.h * cam.scale, h),
  };
}

/** The stored places, without anything unusable. */
export function parsePositions(stored: string | null): Positions {
  let value: unknown;
  try {
    value = JSON.parse(stored ?? "{}");
  } catch {
    // Not JSON: start over.
  }
  if (!value || typeof value !== "object" || Array.isArray(value)) return {};
  const out: Positions = {};
  for (const [id, at] of Object.entries(value as Record<string, Partial<Point> | null>)) {
    if (Number.isFinite(at?.x) && Number.isFinite(at?.y)) out[id] = { x: at!.x!, y: at!.y! };
  }
  return out;
}

/** The places of the agents that still exist; the same object when none is gone. */
export function prune(moved: Positions, agents: Record<string, unknown>): Positions {
  const kept = Object.entries(moved).filter(([id]) => id in agents);
  return kept.length === Object.keys(moved).length ? moved : Object.fromEntries(kept);
}

export const DEFAULT_WIDTH = 460;

export function parseWidth(stored: string | null): number {
  const width = Number(stored);
  return Number.isFinite(width) && width >= MIN_PANEL ? width : DEFAULT_WIDTH;
}

const POSITIONS_KEY = "orpheus.orchestration.positions";
const WIDTH_KEY = "orpheus.orchestration.width";

function read(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function write(key: string, value: string): void {
  try {
    localStorage.setItem(key, value);
  } catch {
    // Places and sizes are only a convenience.
  }
}

export const loadPositions = () => parsePositions(read(POSITIONS_KEY));
export const savePositions = (moved: Positions) => write(POSITIONS_KEY, JSON.stringify(moved));
export const loadWidth = () => parseWidth(read(WIDTH_KEY));
export const saveWidth = (width: number) => write(WIDTH_KEY, String(width));

/** The agent a view has open, on its own screen or beside the canvas. */
const agentOn = (view: View): string | undefined =>
  view.name === "agent" ? view.id : view.name === "orchestration" ? view.agent : undefined;

/** The agent that stops being on screen when one view replaces the other. */
export function agentLeft(from: View, to: View): string | undefined {
  const id = agentOn(from);
  return id === agentOn(to) ? undefined : id;
}
