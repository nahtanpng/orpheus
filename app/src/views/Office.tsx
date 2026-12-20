import { showMenu } from "../components/ContextMenu";
import { Maximize2, Minus, Plus } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { avatarUrl, avatarName, Filo } from "../components/Sprite";
import { useLastTool } from "../lib/useLastTool";
import { useNow } from "../lib/useNow";
import type { Agent, Bot } from "../lib/ipc";
import { type Camera, fit, zoomAt } from "../office/camera";
import { artSize } from "../office/iso";
import { buildOffice, seatOrder } from "../office/layout";
import { hit, Renderer } from "../office/render";
import { DEMO_STEP_MS, demoStaff } from "../office/demo";
import { Sim } from "../office/sim";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { columnOf } from "../store/board";
import { type Activity, activityOf, mainAgent, talkTarget, type Tool } from "../store/office";

const SEATS_KEY = "orpheus.office.seats";

function savedSeats(): (string | null)[] {
  try {
    const value: unknown = JSON.parse(localStorage.getItem(SEATS_KEY) ?? "[]");
    return Array.isArray(value) ? value.map((n) => (typeof n === "string" ? n : null)) : [];
  } catch {
    return [];
  }
}

interface Staff {
  bot: Bot;
  agent: Agent | undefined;
  tool: Tool | undefined;
  activity: Activity;
  talkTo: string | null;
}

function about({ bot, agent, tool, activity }: Staff): string {
  return [
    `${bot.name}${bot.role ? ` · ${bot.role}` : ""}`,
    texts().activities[activity],
    agent && activity !== "coffee" ? agent.title : "",
    agent?.state === "working" && tool ? `${tool.name} ${tool.summary}` : "",
  ].filter(Boolean).join("\n");
}

function Floor({ staff, now, demo }: { staff: Staff[]; now: number; demo: boolean }) {
  const t = useT();
  const open = useApp((s) => s.open);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  // The camera lives in the drawing loop; these buttons reach it from outside.
  const camera = useRef<{ zoom: (step: 1 | -1) => void; reset: () => void }>(undefined);
  const names = staff.map((s) => s.bot.name).sort().join("\n");
  const office = useMemo(() => {
    const order = seatOrder(demo ? [] : savedSeats(), names.split("\n"));
    if (!demo) localStorage.setItem(SEATS_KEY, JSON.stringify(order));
    return buildOffice(order);
  }, [names, demo]);
  const sim = useMemo(() => new Sim(office), [office]);
  const latest = useRef(staff);
  latest.current = staff;

  useEffect(() => {
    sim.update(
      staff.map((s) => ({ name: s.bot.name, activity: s.activity, since: s.agent?.state_since ?? null, talkTo: s.talkTo })),
      Date.now(),
    );
  }, [sim, staff, now]);

  const visit = (name: string) => {
    if (demo) return;
    const agent = latest.current.find((s) => s.bot.name === name)?.agent;
    open(agent ? { name: "agent", id: agent.id } : { name: "bots", bot: name });
  };

  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const renderer = new Renderer(office, avatarUrl);
    const motion = window.matchMedia("(prefers-reduced-motion: reduce)");
    const art = artSize(office);
    let cam: Camera = { scale: 1, x: 0, y: 0 };
    let moved = false;
    let hovered: string | null = null;
    let drag: { x: number; y: number; far: boolean } | null = null;

    const resize = () => {
      const dpr = window.devicePixelRatio || 1;
      canvas.width = Math.round(canvas.clientWidth * dpr);
      canvas.height = Math.round(canvas.clientHeight * dpr);
      if (!moved) cam = fit(canvas.width, canvas.height, art.w, art.h);
    };
    const at = (e: MouseEvent) => {
      const box = canvas.getBoundingClientRect();
      const dpr = window.devicePixelRatio || 1;
      return { x: (e.clientX - box.left) * dpr, y: (e.clientY - box.top) * dpr };
    };
    const under = (e: MouseEvent) => {
      const p = at(e);
      return hit(office, sim, (p.x - cam.x) / cam.scale, (p.y - cam.y) / cam.scale);
    };
    const down = (e: PointerEvent) => {
      if (e.button !== 0) return;
      canvas.setPointerCapture(e.pointerId);
      drag = { ...at(e), far: false };
    };
    const move = (e: PointerEvent) => {
      if (drag) {
        const p = at(e);
        if (!drag.far && Math.abs(p.x - drag.x) + Math.abs(p.y - drag.y) < 5) return;
        cam = { ...cam, x: cam.x + Math.round(p.x - drag.x), y: cam.y + Math.round(p.y - drag.y) };
        drag = { ...p, far: true };
        moved = true;
        canvas.dataset.cursor = "grabbing";
        return;
      }
      const c = under(e);
      hovered = c?.name ?? null;
      const s = latest.current.find((s) => s.bot.name === hovered);
      canvas.title = s ? about(s) : "";
      canvas.dataset.cursor = c ? "pointer" : "grab";
    };
    const up = (e: PointerEvent) => {
      const c = drag && !drag.far ? under(e) : null;
      drag = null;
      canvas.dataset.cursor = "grab";
      if (c) visit(c.name);
    };
    const cancel = () => {
      drag = null;
    };
    let wheeled = 0;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      // A trackpad sends many small deltas; one step per notch is enough.
      if (!e.deltaY || e.timeStamp - wheeled < 120) return;
      wheeled = e.timeStamp;
      const p = at(e);
      cam = zoomAt(cam, p.x, p.y, e.deltaY < 0 ? 1 : -1);
      moved = true;
    };
    const menu = (e: MouseEvent) => {
      const c = under(e);
      if (!c) return;
      const agent = latest.current.find((s) => s.bot.name === c.name)?.agent;
      showMenu(e, [
        ...(agent ? [{ label: texts().menu.open, run: () => useApp.getState().open({ name: "agent", id: agent.id }) }] : []),
        { label: texts().bots.configure, run: () => useApp.getState().open({ name: "bots", bot: c.name }) },
      ]);
    };
    const reset = (e: MouseEvent) => {
      if (under(e)) return;
      moved = false;
      resize();
    };

    camera.current = {
      zoom: (step) => {
        cam = zoomAt(cam, canvas.width / 2, canvas.height / 2, step);
        moved = true;
      },
      reset: () => {
        moved = false;
        resize();
      },
    };

    resize();
    const observer = new ResizeObserver(resize);
    observer.observe(canvas);
    canvas.addEventListener("pointerdown", down);
    canvas.addEventListener("pointermove", move);
    canvas.addEventListener("pointerup", up);
    canvas.addEventListener("pointercancel", cancel);
    canvas.addEventListener("wheel", wheel, { passive: false });
    canvas.addEventListener("dblclick", reset);
    canvas.addEventListener("contextmenu", menu);

    let frame = 0;
    let last = performance.now();
    const loop = (t: number) => {
      frame = requestAnimationFrame(loop);
      // After the window was hidden, bots resume where they were instead of jumping.
      const dt = Math.min(t - last, 100);
      last = t;
      if (document.hidden) return;
      const clock = Date.now();
      sim.still = motion.matches;
      sim.tick(dt, clock);
      const avatars = Object.fromEntries(latest.current.map((s) => [s.bot.name, avatarName(s.bot)]));
      renderer.draw(ctx, cam, sim, clock, avatars, hovered, window.devicePixelRatio || 1);
    };
    frame = requestAnimationFrame(loop);
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      canvas.removeEventListener("pointerdown", down);
      canvas.removeEventListener("pointermove", move);
      canvas.removeEventListener("pointerup", up);
      canvas.removeEventListener("pointercancel", cancel);
      canvas.removeEventListener("wheel", wheel);
      canvas.removeEventListener("dblclick", reset);
      canvas.removeEventListener("contextmenu", menu);
      camera.current = undefined;
    };
  }, [office, sim, demo]);

  return (
    <div className="office">
      <canvas ref={canvasRef} className="office-canvas" data-cursor="grab" aria-hidden />
      <div className="office-zoom" role="group" aria-label={t.office.zoom}>
        <button className="btn sm" aria-label={t.office.zoomIn} title={t.office.zoomIn} onClick={() => camera.current?.zoom(1)}><Plus size={14} /></button>
        <button className="btn sm" aria-label={t.office.zoomOut} title={t.office.zoomOut} onClick={() => camera.current?.zoom(-1)}><Minus size={14} /></button>
        <button className="btn sm" aria-label={t.office.zoomReset} title={t.office.zoomReset} onClick={() => camera.current?.reset()}><Maximize2 size={14} /></button>
      </div>
      {/* The canvas says nothing to a keyboard or a screen reader. */}
      <ul className="office-list">
        {staff.map((s) => (
          <li key={s.bot.name}>
            <button onClick={() => visit(s.bot.name)}>{`${s.bot.name}: ${t.activities[s.activity]}`}</button>
          </li>
        ))}
      </ul>
    </div>
  );
}

export function Office() {
  const t = useT();
  const bots = useApp((s) => s.bots);
  const agents = useApp((s) => s.agents);
  const messages = useApp((s) => s.messages);
  const open = useApp((s) => s.open);
  const now = useNow(2000);
  const mains = useMemo(() => {
    const all = Object.values(agents);
    return bots.map((bot) => ({ bot, agent: mainAgent(all, bot.name) }));
  }, [bots, agents]);
  const tools = useLastTool(
    mains.flatMap(({ agent }) => (agent?.kind === "claude" && agent.state === "working" ? [agent.id] : [])),
  );
  const [demoSince, setDemoSince] = useState<number | null>(null);
  const step = demoSince === null ? 0 : Math.floor(Math.max(0, now - demoSince) / DEMO_STEP_MS);
  const fake = useMemo(() => (demoSince === null ? null : demoStaff(step, demoSince)), [demoSince, step]);
  const real = useMemo(() => {
    const names = bots.map((b) => b.name);
    return mains.map(({ bot, agent }): Staff => {
      const tool = agent && tools[agent.id];
      return {
        bot, agent, tool,
        activity: activityOf(bot, agent, tool, messages, now, names),
        talkTo: talkTarget(bot.name, names, messages, now),
      };
    });
  }, [bots, mains, tools, messages, now]);
  const staff = fake ?? real;
  const count = (column: string) => real.filter(({ agent }) => agent && columnOf(agent.state) === column).length;

  return (
    <main className="shell">
      <header className="top">
        <h1>{t.sidebar.office}</h1>
        {!fake && bots.length > 0 && (
          <span className="meta ell">
            {t.office.summary(bots.length, count("working"), count("turn"))}
          </span>
        )}
        {import.meta.env.DEV && (
          <button className="btn" style={{ marginLeft: "auto" }} onClick={() => setDemoSince(fake ? null : Date.now())}>
            {fake ? "Stop demo" : "Demo"}
          </button>
        )}
      </header>
      {staff.length === 0 ? (
        <div style={{ flex: 1, display: "flex" }}>
          <div style={{ margin: "auto", display: "flex", flexDirection: "column", alignItems: "center", gap: 14, textAlign: "center", maxWidth: 420 }}>
            <Filo pose="sleep" scale={6} />
            <h2 style={{ fontSize: 20, fontWeight: 600 }}>{t.office.empty}</h2>
            <p className="muted">{t.office.emptyHint}</p>
            <button className="btn white" onClick={() => open({ name: "bots" })}>{t.bots.create}</button>
          </div>
        </div>
      ) : (
        <>
          <Floor staff={staff} now={now} demo={fake !== null} />
          <div className="office-legend">
            {(Object.keys(t.activities) as Activity[]).map((a) => (
              <span key={a}>{t.activities[a]} <b>{staff.filter((s) => s.activity === a).length}</b></span>
            ))}
          </div>
        </>
      )}
    </main>
  );
}
