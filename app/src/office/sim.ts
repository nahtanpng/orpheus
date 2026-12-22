// Moves the bots around the office. No DOM: time and randomness come from outside.
import type { Activity } from "../store/office";
import { type Dir, type Office, type Seat, type SpotKind, type Tile, TILE } from "./layout";
import { findPath } from "./path";

export type Mode = "work" | "wait" | "celebrate" | "talk" | "idle" | "nap";
export type Pose = "stand" | "walk" | "sit" | "type" | "coffee" | "wave" | "cheer" | "sleep";

/** How long a bot is idle before it falls asleep at its desk. */
export const NAP_MS = 10 * 60_000;

export function modeFor(activity: Activity, idleFor: number): Mode {
  switch (activity) {
    case "asking": return "wait";
    case "celebrating": return "celebrate";
    case "talking": return "talk";
    case "coffee": return idleFor >= NAP_MS ? "nap" : "idle";
    default: return "work";
  }
}

export interface Input {
  name: string;
  activity: Activity;
  /** When the bot went idle, in ms; null if it never had an agent. */
  since: number | null;
  /** The bot it is talking to, if any. */
  talkTo: string | null;
}

const OUTINGS: [SpotKind | "stretch", number][] = [
  ["coffee", 18], ["water", 12], ["kitchen-seat", 10], ["sofa", 12],
  ["window", 7], ["shelf", 6], ["stretch", 8],
];

export interface Character {
  name: string;
  /** Centre of the tile the bot stands on, in art pixels. */
  x: number;
  y: number;
  tile: Tile;
  dir: Dir;
  pose: Pose;
  path: Tile[];
  running: boolean;
  activity: Activity;
  mode: Mode;
  talkTo: string | null;
  firstSeen: number;
  /** Where it is going or staying, and how it looks once there. */
  goal: Seat;
  arrivalPose: Pose;
  /** Reserved spot, if the goal is one. */
  spot: string | null;
  /** When the current rest or outing ends. */
  until: number;
  out: boolean;
}

const WALK = 3.2 * TILE;
const RUN = 6 * TILE;

const WORK_POSES: Partial<Record<Activity, Pose>> = { typing: "type", terminal: "type", web: "type" };

function seeded(text: string): () => number {
  let s = [...text].reduce((h, c) => (Math.imul(h, 31) + c.charCodeAt(0)) >>> 0, 7);
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = Math.imul(s ^ (s >>> 15), 1 | s);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const centre = (t: Tile) => ({ x: t.x * TILE + TILE / 2, y: t.y * TILE + TILE / 2 });

export class Sim {
  readonly characters = new Map<string, Character>();
  private readonly office: Office;
  private rngs = new Map<string, () => number>();
  /** Without motion, bots appear where they are going. */
  still = false;

  constructor(office: Office) {
    this.office = office;
  }

  update(inputs: Input[], now: number) {
    const names = new Set(inputs.map((i) => i.name));
    for (const name of this.characters.keys()) if (!names.has(name)) this.characters.delete(name);
    for (const input of inputs) {
      const desk = this.office.desks[input.name];
      if (!desk) continue;
      let c = this.characters.get(input.name);
      const fresh = !c;
      if (!c) {
        c = {
          name: input.name, ...centre(desk.tile), tile: desk.tile, dir: desk.dir, pose: "sit",
          path: [], running: false, activity: input.activity, mode: "idle", talkTo: null,
          firstSeen: now, goal: desk, arrivalPose: "sit", spot: null, until: 0, out: false,
        };
        this.characters.set(input.name, c);
      }
      const mode = modeFor(input.activity, now - (input.since ?? c.firstSeen));
      const changed = fresh || mode !== c.mode || input.talkTo !== c.talkTo;
      c.activity = input.activity;
      c.mode = mode;
      c.talkTo = input.talkTo;
      if (changed) this.plan(c, now);
      else if (mode === "work") {
        c.arrivalPose = WORK_POSES[c.activity] ?? "sit";
        if (!c.path.length) c.pose = c.arrivalPose;
      }
      if (fresh) this.arrive(c);
    }
  }

  tick(dt: number, now: number) {
    for (const c of this.characters.values()) {
      if (c.path.length) {
        if (this.still) this.arrive(c);
        else this.walk(c, dt);
        // Time at a spot only counts once the bot got there.
        if (!c.path.length && c.mode === "idle") c.until = now + this.stay(c, c.out);
      } else if (c.mode === "idle" && now >= c.until) {
        if (c.out) this.rest(c, now);
        else this.outing(c, now);
      }
    }
  }

  private rng(name: string) {
    let r = this.rngs.get(name);
    if (!r) this.rngs.set(name, (r = seeded(name)));
    return r;
  }

  private stay(c: Character, out: boolean) {
    return (out ? 6_000 : 8_000) + this.rng(c.name)() * (out ? 12_000 : 16_000);
  }

  private plan(c: Character, now: number) {
    const desk = this.office.desks[c.name];
    switch (c.mode) {
      case "work": return this.go(c, desk, WORK_POSES[c.activity] ?? "sit", false);
      case "wait": return this.go(c, desk, "wave", true);
      case "celebrate": return this.go(c, desk, "cheer", false);
      case "nap": return this.go(c, desk, "sleep", false);
      case "idle": return this.rest(c, now);
      case "talk": {
        const other = c.talkTo ? this.office.desks[c.talkTo] : undefined;
        if (!other) return this.go(c, desk, "sit", false);
        return this.go(c, this.beside(other), "stand", false);
      }
    }
  }

  /** A free tile next to someone's chair, looking at them. */
  private beside(seat: Seat): Seat {
    const { x, y } = seat.tile;
    const options: Seat[] = [
      { tile: { x: x - 1, y }, dir: "right" },
      { tile: { x: x + 1, y }, dir: "left" },
      { tile: { x, y: seat.dir === "up" ? y + 1 : y - 1 }, dir: seat.dir },
    ];
    const taken = (t: Tile) => [...this.characters.values()].some((o) => o.goal.tile.x === t.x && o.goal.tile.y === t.y);
    const free = options.filter((o) => this.office.walkable[o.tile.y * this.office.cols + o.tile.x]);
    return free.find((o) => !taken(o.tile)) ?? free[0] ?? seat;
  }

  private rest(c: Character, now: number) {
    this.go(c, this.office.desks[c.name], "sit", false);
    c.until = now + this.stay(c, false);
  }

  private outing(c: Character, now: number) {
    const rng = this.rng(c.name);
    const reserved = new Set([...this.characters.values()].map((o) => o.spot));
    const free = this.office.spots.filter((s) => !reserved.has(s.id));
    const choices = OUTINGS.filter(([kind]) => kind === "stretch" || free.some((s) => s.kind === kind));
    let r = rng() * choices.reduce((sum, [, weight]) => sum + weight, 0);
    const [kind] = choices.find(([, weight]) => (r -= weight) < 0) ?? choices[choices.length - 1];
    if (kind === "stretch") {
      const desk = this.office.desks[c.name];
      this.go(c, desk, "cheer", false);
    } else {
      const of = free.filter((s) => s.kind === kind);
      const spot = of[Math.floor(rng() * of.length)];
      const pose = kind === "coffee" || kind === "water" ? "coffee" : kind === "sofa" || kind === "kitchen-seat" ? "sit" : "stand";
      this.go(c, spot, pose, false);
      c.spot = spot.id;
    }
    c.out = true;
    c.until = now + this.stay(c, true);
  }

  private go(c: Character, goal: Seat, pose: Pose, running: boolean) {
    c.spot = null;
    c.out = false;
    c.goal = goal;
    c.arrivalPose = pose;
    c.running = running;
    c.path = findPath(this.office, c.tile, goal.tile) ?? [];
    if (!c.path.length) this.arrive(c);
    else c.pose = "walk";
  }

  private arrive(c: Character) {
    c.path = [];
    c.tile = c.goal.tile;
    Object.assign(c, centre(c.tile));
    c.dir = c.goal.dir;
    c.pose = c.arrivalPose;
  }

  private walk(c: Character, dt: number) {
    let left = ((c.running ? RUN : WALK) * dt) / 1000;
    while (c.path.length && left > 0) {
      const next = centre(c.path[0]);
      const dx = next.x - c.x;
      const dy = next.y - c.y;
      const dist = Math.abs(dx) + Math.abs(dy);
      if (dx) c.dir = dx > 0 ? "right" : "left";
      else if (dy) c.dir = dy > 0 ? "down" : "up";
      if (dist <= left) {
        left -= dist;
        c.x = next.x;
        c.y = next.y;
        c.tile = c.path.shift()!;
      } else {
        c.x += Math.sign(dx) * Math.min(Math.abs(dx), left);
        if (!dx) c.y += Math.sign(dy) * left;
        left = 0;
      }
    }
    if (!c.path.length) this.arrive(c);
  }
}
