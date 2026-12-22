import { describe, expect, it } from "vitest";
import type { Activity } from "../store/office";
import { buildOffice } from "./layout";
import { type Input, modeFor, NAP_MS, Sim } from "./sim";

const office = buildOffice(["ada", "bob", "cy", "dee", "eve", "fay"]);
const bot = (name: string, activity: Activity, talkTo: string | null = null, since: number | null = 0): Input =>
  ({ name, activity, talkTo, since });

function run(sim: Sim, from: number, to: number, each: (now: number) => void = () => {}) {
  for (let now = from; now <= to; now += 100) {
    sim.tick(100, now);
    each(now);
  }
}

describe("modeFor", () => {
  it.each([
    ["typing", 0, "work"], ["asking", 0, "wait"], ["celebrating", 0, "celebrate"],
    ["talking", 0, "talk"], ["coffee", NAP_MS - 1, "idle"], ["coffee", NAP_MS, "nap"],
  ] as const)("%s after %i is %s", (activity, idleFor, mode) => {
    expect(modeFor(activity, idleFor)).toBe(mode);
  });
});

describe("Sim", () => {
  it("opens with a working bot already at its desk", () => {
    const sim = new Sim(office);
    sim.update([bot("ada", "typing")], 0);
    expect(sim.characters.get("ada")).toMatchObject({ tile: office.desks.ada.tile, pose: "type", path: [] });
  });

  it("changes pose with the tool, without leaving the desk", () => {
    const sim = new Sim(office);
    sim.update([bot("ada", "typing")], 0);
    sim.update([bot("ada", "reading")], 100);
    expect(sim.characters.get("ada")).toMatchObject({ pose: "sit", path: [] });
  });

  it("sends an idle bot to a spot and later back to its desk", () => {
    const sim = new Sim(office);
    sim.update([bot("ada", "coffee")], 0);
    let away = false;
    let back = false;
    run(sim, 0, 300_000, () => {
      const c = sim.characters.get("ada")!;
      if (c.spot && !c.path.length) away = true;
      if (away && !c.out && !c.path.length) back = true;
    });
    expect(away && back).toBe(true);
  });

  it("runs back to the desk and waves when the bot needs you", () => {
    const sim = new Sim(office);
    sim.update([bot("ada", "coffee")], 0);
    const c = sim.characters.get("ada")!;
    c.tile = office.spots[0].tile;
    sim.update([bot("ada", "asking")], 1000);
    expect(c.running).toBe(true);
    run(sim, 1000, 20_000);
    expect(c).toMatchObject({ tile: office.desks.ada.tile, pose: "wave" });
  });

  it("falls asleep at the desk after ten idle minutes", () => {
    const sim = new Sim(office);
    sim.update([bot("ada", "coffee", null, 0)], NAP_MS);
    expect(sim.characters.get("ada")).toMatchObject({ tile: office.desks.ada.tile, pose: "sleep" });
  });

  it("walks over to the desk of the bot it talks to", () => {
    const sim = new Sim(office);
    sim.update([bot("ada", "typing"), bot("fay", "typing")], 0);
    sim.update([bot("ada", "talking", "fay"), bot("fay", "typing")], 100);
    run(sim, 100, 30_000);
    const c = sim.characters.get("ada")!;
    const d = office.desks.fay.tile;
    expect(Math.abs(c.tile.x - d.x) + Math.abs(c.tile.y - d.y)).toBe(1);
    expect(c.pose).toBe("stand");
  });

  it("never gives one spot to two bots", () => {
    const sim = new Sim(office);
    const names = Object.keys(office.desks);
    sim.update(names.map((n) => bot(n, "coffee")), 0);
    run(sim, 0, 540_000, () => {
      const spots = [...sim.characters.values()].flatMap((c) => (c.spot ? [c.spot] : []));
      expect(new Set(spots).size).toBe(spots.length);
    });
  });

  it("teleports when motion is off", () => {
    const sim = new Sim(office);
    sim.still = true;
    sim.update([bot("ada", "typing"), bot("fay", "typing")], 0);
    sim.update([bot("ada", "talking", "fay"), bot("fay", "typing")], 100);
    sim.tick(16, 116);
    expect(sim.characters.get("ada")!.path).toEqual([]);
  });

  it("forgets a bot that was deleted", () => {
    const sim = new Sim(office);
    sim.update([bot("ada", "typing")], 0);
    sim.update([], 100);
    expect(sim.characters.size).toBe(0);
  });
});
