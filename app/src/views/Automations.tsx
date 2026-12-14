import { useEffect, useState } from "react";
import { addProject } from "../components/Sidebar";
import { Filo } from "../components/Sprite";
import { CloseButton, Dialog } from "../components/ui";
import { type AgentKind, api, type Automation, type AutomationRun, type Scheduled } from "../lib/ipc";
import { useApp } from "../store/app";
import { baseName, describeSchedule, EFFORTS, parseSchedule, type Schedule, scheduleText } from "../store/board";

const OUTCOMES: Record<AutomationRun["status"], string> = {
  ran: "ran",
  skipped_precheck: "skipped: the precheck failed",
  skipped_running: "skipped: the previous run is still at work",
  skipped_limit: "skipped: too many agents running",
  failed: "failed",
};

const when = (at: number) => new Date(at).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

export function AutomationsView() {
  const { fail, open, toast } = useApp.getState();
  const [list, setList] = useState<Scheduled[]>();
  const [editing, setEditing] = useState<Automation>();
  const [history, setHistory] = useState<{ id: string; runs: AutomationRun[] }>();
  const [removing, setRemoving] = useState("");
  const [round, setRound] = useState(0);
  const reload = () => setRound((n) => n + 1);

  useEffect(() => {
    let stale = false;
    const load = () => api.automations().then((l) => !stale && setList(l)).catch((e) => fail(e, "Could not list the automations"));
    void load();
    // Runs happen in the daemon, with no event of their own.
    const timer = setInterval(load, 15000);
    return () => {
      stale = true;
      clearInterval(timer);
    };
  }, [round, fail]);

  const save = (automation: Automation) => api.saveAutomation(automation).then(reload).catch((e) => fail(e, "The automation was not saved"));
  const run = (id: string) =>
    api
      .runAutomation(id)
      .then((r) => {
        toast({ text: r.status === "ran" ? "Automation started." : `Not started: ${OUTCOMES[r.status]}. ${r.detail}` });
        reload();
      })
      .catch((e) => fail(e, "The automation did not run"));
  const showRuns = (id: string) =>
    history?.id === id ? setHistory(undefined) : api.automationRuns(id).then((runs) => setHistory({ id, runs })).catch((e) => fail(e));

  return (
    <main className="shell">
      <header className="top">
        <h1>Automations</h1>
        <span className="meta">prompts run on a schedule, in this computer's time</span>
        <span style={{ marginLeft: "auto" }} />
        <button className="btn white" onClick={() => setEditing(blank())}>New automation</button>
      </header>
      <div style={{ flex: 1, overflow: "auto", padding: "20px 24px" }}>
        {list && !list.length && (
          <div className="empty" style={{ border: 0 }}>
            <Filo pose="idle" scale={2} />
            <span>No automations yet. They run while the daemon is up, even with the window closed.</span>
          </div>
        )}
        <div style={{ maxWidth: 820, display: "flex", flexDirection: "column", gap: 10 }}>
          {list?.map((a) => (
            <article key={a.id} className="card" style={{ gap: 8 }}>
              <div className="row" style={{ gap: 8 }}>
                <button className={`opt ${a.enabled ? "on" : ""}`} role="switch" aria-checked={a.enabled} aria-label={`${a.name} enabled`} onClick={() => save({ ...a, enabled: !a.enabled })}>
                  <span className="sw" aria-hidden />
                </button>
                <strong className="ell" style={{ fontWeight: 600 }}>{a.name}</strong>
                <span className="meta ell">{baseName(a.project)} · {describeSchedule(a.schedule)}</span>
                <span style={{ marginLeft: "auto" }} />
                <button className="btn sm" onClick={() => run(a.id)}>Run now</button>
                <button className="btn sm ghost" onClick={() => setEditing(a)}>Edit</button>
                <button
                  className="btn sm danger"
                  onBlur={() => setRemoving("")}
                  onClick={() => (removing === a.id ? api.deleteAutomation(a.id).then(reload).catch((e) => fail(e)) : setRemoving(a.id))}
                >
                  {removing === a.id ? "Delete it?" : "Delete"}
                </button>
              </div>
              <span className="clamp muted">{a.prompt}</span>
              <div className="row meta" style={{ gap: 8 }}>
                <span>{a.next_run_at ? `next ${when(a.next_run_at)}` : "off"}</span>
                {a.last_run && <span className="ell" title={a.last_run.detail}>· last {when(a.last_run.at)}, {OUTCOMES[a.last_run.status]}</span>}
                <span style={{ marginLeft: "auto" }} />
                <button className="btn sm ghost" aria-expanded={history?.id === a.id} onClick={() => showRuns(a.id)}>History</button>
              </div>
              {history?.id === a.id && (
                <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                  {!history.runs.length && <span className="meta">It has not run yet.</span>}
                  {history.runs.map((r) => (
                    <div key={r.at} className="row" style={{ gap: 8, fontSize: 13 }}>
                      <span className="mono">{when(r.at)}</span>
                      <span className="ell" title={r.detail}>{OUTCOMES[r.status]}{r.detail && `: ${r.detail}`}</span>
                      <span style={{ marginLeft: "auto" }} />
                      {r.agent && <button className="btn sm ghost" onClick={() => open({ name: "agent", id: r.agent! })}>Open</button>}
                    </div>
                  ))}
                </div>
              )}
            </article>
          ))}
        </div>
      </div>
      {editing && <Editor initial={editing} onClose={() => setEditing(undefined)} onSaved={() => (setEditing(undefined), reload())} />}
    </main>
  );
}

const blank = (): Automation => {
  const { projects, filter } = useApp.getState();
  return {
    id: "",
    name: "",
    project: filter ?? projects[projects.length - 1] ?? "",
    prompt: "",
    kind: null,
    bot: null,
    model: null,
    effort: null,
    saving: null,
    schedule: "daily 09:00",
    precheck: null,
    worktree: true,
    enabled: true,
    since: 0,
    last_run_at: null,
  };
};

function Editor({ initial, onClose, onSaved }: { initial: Automation; onClose: () => void; onSaved: () => void }) {
  const projects = useApp((s) => s.projects);
  const bots = useApp((s) => s.bots);
  const defaultAgent = useApp((s) => s.settings.default_agent);
  const [a, setA] = useState(initial);
  const [schedule, setSchedule] = useState<Schedule>(() => parseSchedule(initial.schedule));
  const [busy, setBusy] = useState(false);
  const set = (change: Partial<Automation>) => setA({ ...a, ...change });
  const who = a.bot ? `bot:${a.bot}` : (a.kind ?? (defaultAgent === "codex" ? "codex" : "claude"));
  const family = (bots.find((b) => b.name === a.bot)?.agent ?? a.kind ?? defaultAgent) === "codex" ? "codex" : "claude";

  const save = () => {
    if (busy) return;
    setBusy(true);
    api
      .saveAutomation({ ...a, schedule: scheduleText(schedule) })
      .then(onSaved)
      .catch((e) => (useApp.getState().fail(e, "The automation was not saved"), setBusy(false)));
  };

  return (
    <Dialog label="Automation" width={600} onClose={onClose} onConfirm={save}>
      <div className="dhead">
        <h2 style={{ flex: 1 }}>{a.id ? "Edit automation" : "New automation"}</h2>
        <CloseButton onClick={onClose} />
      </div>
      <div className="dbody" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
        <input aria-label="Name" className="field" autoFocus placeholder="Name, such as Nightly dependency bump" value={a.name} onChange={(e) => set({ name: e.target.value })} />
        <textarea aria-label="Prompt" className="field" rows={4} style={{ height: "auto", padding: 10 }} placeholder="What should the agent do each time?" value={a.prompt} onChange={(e) => set({ prompt: e.target.value })} />
        <div className="row" style={{ gap: 8 }}>
          <select aria-label="Project" className="field mono" style={{ flex: 1 }} value={a.project} onChange={(e) => set({ project: e.target.value })}>
            {projects.map((p) => <option key={p} value={p}>{baseName(p)}</option>)}
          </select>
          <button className="btn sm" onClick={async () => set({ project: (await addProject()) ?? a.project })}>Add project</button>
        </div>
        <div className="row" style={{ gap: 8 }}>
          <select
            aria-label="Run by"
            className="field mono"
            value={who}
            onChange={(e) => {
              const v = e.target.value;
              set(v.startsWith("bot:") ? { bot: v.slice(4), kind: null, model: null, effort: null } : { bot: null, kind: v as AgentKind, model: null, effort: null });
            }}
          >
            <option value="claude">Claude</option>
            <option value="codex">Codex</option>
            {bots.map((b) => <option key={b.name} value={`bot:${b.name}`}>{b.name}</option>)}
          </select>
          <input aria-label="Model" className="field mono" style={{ flex: 1 }} placeholder="default model" value={a.model ?? ""} onChange={(e) => set({ model: e.target.value || null })} />
          <select aria-label="Effort" className="field mono" value={a.effort ?? ""} onChange={(e) => set({ effort: e.target.value || null })}>
            <option value="">effort</option>
            {EFFORTS[family].map((v) => <option key={v} value={v}>{v}</option>)}
          </select>
        </div>
        <div className="row" style={{ gap: 8 }}>
          <select aria-label="Repeats" className="field mono" value={schedule.every} onChange={(e) => setSchedule({ ...schedule, every: e.target.value as Schedule["every"] })}>
            <option value="hourly">Hourly</option>
            <option value="daily">Daily</option>
            <option value="weekdays">Weekdays</option>
            <option value="weekly">Weekly</option>
            <option value="cron">Cron</option>
          </select>
          {schedule.every === "weekly" && (
            <select aria-label="Day" className="field mono" value={schedule.day} onChange={(e) => setSchedule({ ...schedule, day: e.target.value })}>
              {["mon", "tue", "wed", "thu", "fri", "sat", "sun"].map((d) => <option key={d} value={d}>{d}</option>)}
            </select>
          )}
          {["daily", "weekdays", "weekly"].includes(schedule.every) && (
            <input aria-label="Time" type="time" className="field mono" value={schedule.time} onChange={(e) => setSchedule({ ...schedule, time: e.target.value })} />
          )}
          {schedule.every === "cron" && (
            <input aria-label="Cron expression" className="field mono" style={{ flex: 1 }} placeholder="minute hour day month weekday" value={schedule.cron} onChange={(e) => setSchedule({ ...schedule, cron: e.target.value })} />
          )}
        </div>
        <input aria-label="Precheck command" className="field mono" placeholder="Precheck command (optional): the run is skipped if it fails" value={a.precheck ?? ""} onChange={(e) => set({ precheck: e.target.value || null })} />
        <div className="row" style={{ gap: 8 }}>
          <button className={`opt ${a.worktree ? "on" : ""}`} role="switch" aria-checked={a.worktree} onClick={() => set({ worktree: !a.worktree })}>
            <span className="sw" aria-hidden />Separate worktree
          </button>
          <button className={`opt ${a.saving ? "on" : ""}`} role="switch" aria-checked={!!a.saving} onClick={() => set({ saving: a.saving ? null : true })}>
            <span className="sw" aria-hidden />Save tokens
          </button>
        </div>
      </div>
      <div className="dfoot">
        <button className="btn ghost" onClick={onClose}>Cancel</button>
        <button className="btn white" disabled={busy} onClick={save}>Save</button>
      </div>
    </Dialog>
  );
}
