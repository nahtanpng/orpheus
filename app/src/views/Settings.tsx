import { open as pickFolder } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api, type Price, type Settings } from "../lib/ipc";
import { useApp } from "../store/app";
import { EFFORTS, KINDS } from "../store/board";
import { type Action, ACTIONS, bindings, comboOf } from "../store/shortcuts";

export function SettingsView() {
  const settings = useApp((s) => s.settings);
  const { fail, apply } = useApp.getState();

  const save = (change: Partial<Settings>) =>
    api
      .saveSettings({ ...useApp.getState().settings, ...change })
      .then((saved) => apply({ type: "settings", settings: saved }))
      .catch((e) => fail(e, "The settings were not saved"));

  return (
    <main className="shell">
      <header className="top">
        <h1>Settings</h1>
        <span className="meta">saved as you change them</span>
      </header>
      <div style={{ flex: 1, overflow: "auto", padding: "20px 24px" }}>
        <div style={{ maxWidth: 640, display: "flex", flexDirection: "column", gap: 28 }}>
          <Section title="Agents" hint="Used by new tasks. A bot's own model and effort come first.">
            <Row label="Default agent">
              {KINDS.map(([kind, label]) => (
                <Option key={kind} on={settings.default_agent === kind} onClick={() => save({ default_agent: kind })}>{label}</Option>
              ))}
            </Row>
            {(["claude", "codex"] as const).map((kind) => (
              <AgentRows key={kind} kind={kind} settings={settings} save={save} />
            ))}
          </Section>
          <Section title="Token saving" hint="For tasks started with “Save tokens”. The model and effort asked for a task still win; these come before the bot's.">
            <Row label="By default">
              <Toggle on={settings.saving.enabled} onClick={() => save({ saving: { ...settings.saving, enabled: !settings.saving.enabled } })}>
                Save tokens on new tasks and apply the limits to all
              </Toggle>
            </Row>
            {(["claude", "codex"] as const).map((kind) => (
              <AgentRows key={kind} kind={kind} settings={settings.saving} save={(change) => save({ saving: { ...settings.saving, ...change } })} />
            ))}
            <Limit label="Messages per chat" value={settings.saving.max_thread_messages} min={2} save={(n) => save({ saving: { ...settings.saving, max_thread_messages: n } })} />
            <Limit label="Running agents" value={settings.saving.max_live_agents} min={1} save={(n) => save({ saving: { ...settings.saving, max_live_agents: n } })} />
            <Row label="Answers">
              <Toggle on={settings.saving.brief} onClick={() => save({ saving: { ...settings.saving, brief: !settings.saving.brief } })}>
                Ask for short answers
              </Toggle>
            </Row>
          </Section>
          <Section title="Auto-fix CI" hint="Sends new failed checks and collaborators' review comments to the agent of a pull request, without being asked, up to 3 times. It spends tokens on its own.">
            <Row label="By default">
              <Toggle on={settings.auto_fix.enabled} onClick={() => save({ auto_fix: { ...settings.auto_fix, enabled: !settings.auto_fix.enabled } })}>
                Turn it on for new tasks with a worktree
              </Toggle>
            </Row>
            <Limit label="Minutes between looks" value={settings.auto_fix.minutes} min={1} save={(n) => save({ auto_fix: { ...settings.auto_fix, minutes: n } })} />
          </Section>
          <Section title="Stuck workers" hint="After this long without moving, a worker's coordinator is told.">
            <Limit label="Minutes waiting" value={settings.workers.waiting_minutes} min={1} save={(n) => save({ workers: { ...settings.workers, waiting_minutes: n } })} />
            <Limit label="Minutes quiet" value={settings.workers.quiet_minutes} min={1} save={(n) => save({ workers: { ...settings.workers, quiet_minutes: n } })} />
          </Section>
          <Section title="Prices" hint="USD per million tokens, to estimate spend. Yours replace the built-in list prices. A model name ending in +long applies to very long prompts.">
            <Prices custom={settings.prices} save={save} />
          </Section>
          <Section title="Notifications" hint="Shown while Orpheus is open.">
            <Row label="Notify me">
              <Toggle on={settings.notifications.needs_you} onClick={() => save({ notifications: { ...settings.notifications, needs_you: !settings.notifications.needs_you } })}>
                When an agent needs me
              </Toggle>
              <Toggle on={settings.notifications.done} onClick={() => save({ notifications: { ...settings.notifications, done: !settings.notifications.done } })}>
                When an agent finishes
              </Toggle>
            </Row>
          </Section>
          <Section title="Shortcuts" hint="Click one and press the new combination. Esc cancels.">
            {ACTIONS.map((a) => (
              <Shortcut key={a.id} action={a.id} label={a.label} custom={settings.shortcuts} save={save} />
            ))}
          </Section>
          <Section title="Worktrees" hint="Existing worktrees stay where they are.">
            <Row label="Folder">
              <span className="mono ell" style={{ fontSize: 12, maxWidth: 320 }}>{settings.worktrees_dir ?? "~/.orpheus/worktrees (default)"}</span>
              <button
                className="btn sm"
                onClick={async () => {
                  const dir = await pickFolder({ directory: true });
                  if (dir) void save({ worktrees_dir: dir });
                }}
              >
                Choose…
              </button>
              {settings.worktrees_dir && <button className="btn sm ghost" onClick={() => save({ worktrees_dir: null })}>Use default</button>}
            </Row>
          </Section>
        </div>
      </div>
    </main>
  );
}

type Save = (change: Partial<Settings>) => Promise<unknown>;

const PRICE_FIELDS: [keyof Price, string][] = [["input", "Input"], ["output", "Output"], ["cache_read", "Cache read"], ["cache_write", "Cache write"]];
const EMPTY = { model: "", input: "", output: "", cache_read: "", cache_write: "" };

function Prices({ custom, save }: { custom: Settings["prices"]; save: Save }) {
  const [builtIn, setBuiltIn] = useState<Settings["prices"]>({});
  const [draft, setDraft] = useState(EMPTY);
  useEffect(() => void api.priceTable().then(setBuiltIn).catch(() => {}), []);

  // Picking a known model starts from its list price.
  const choose = (model: string) => {
    const known = custom[model] ?? builtIn[model];
    setDraft(
      known
        ? { model, input: String(known.input), output: String(known.output), cache_read: String(known.cache_read), cache_write: String(known.cache_write) }
        : { ...draft, model },
    );
  };
  const add = (e: React.FormEvent) => {
    e.preventDefault();
    const model = draft.model.trim();
    if (!model || draft.input === "" || draft.output === "") return;
    const price = { input: Number(draft.input), output: Number(draft.output), cache_read: Number(draft.cache_read), cache_write: Number(draft.cache_write) };
    void save({ prices: { ...custom, [model]: price } }).then(() => setDraft(EMPTY));
  };

  return (
    <>
      {Object.entries(custom).map(([model, price]) => (
        <Row key={model} label={model} wide>
          <span className="meta">{PRICE_FIELDS.map(([f, name]) => `${name.toLowerCase()} $${price[f]}`).join(" · ")}</span>
          <button
            className="btn sm ghost"
            onClick={() => {
              const rest = { ...custom };
              delete rest[model];
              void save({ prices: rest });
            }}
          >
            Remove
          </button>
        </Row>
      ))}
      <form className="row" style={{ flexWrap: "wrap", gap: 6 }} onSubmit={add}>
        <input aria-label="Model" className="field mono" style={{ width: 220 }} list="price-models" placeholder="model" value={draft.model} onChange={(e) => choose(e.target.value)} />
        <datalist id="price-models">
          {Object.keys(builtIn).map((m) => <option key={m} value={m} />)}
        </datalist>
        {PRICE_FIELDS.map(([field, name]) => (
          <input key={field} aria-label={name} placeholder={name} className="field mono" style={{ width: 128 }} type="number" min="0" step="any" value={draft[field]} onChange={(e) => setDraft({ ...draft, [field]: e.target.value })} />
        ))}
        <button className="btn sm">Set price</button>
      </form>
    </>
  );
}

function Limit({ label, value, min, save }: { label: string; value: number; min: number; save: (n: number) => Promise<unknown> }) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(value)), [value]);
  const commit = () => {
    const n = Math.floor(Number(text));
    if (n >= min && n !== value) void save(n);
    else setText(String(value));
  };
  return (
    <Row label={label}>
      <input aria-label={label} className="field mono" style={{ width: 92 }} type="number" min={min} value={text} onChange={(e) => setText(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()} />
    </Row>
  );
}

function AgentRows({ kind, settings, save }: { kind: "claude" | "codex"; settings: Pick<Settings, "claude" | "codex">; save: Save }) {
  const current = settings[kind];
  const name = kind === "claude" ? "Claude" : "Codex";
  const [model, setModel] = useState(current.model ?? "");
  useEffect(() => setModel(current.model ?? ""), [current.model]);
  return (
    <>
      <Row label={`${name} model`}>
        <input
          aria-label={`${name} model`}
          className="field mono"
          style={{ width: 240 }}
          placeholder="agent default"
          value={model}
          onChange={(e) => setModel(e.target.value)}
          onBlur={() => model !== (current.model ?? "") && save({ [kind]: { ...current, model: model || null } })}
          onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
        />
      </Row>
      <Row label={`${name} effort`}>
        {["", ...EFFORTS[kind]].map((v) => (
          <Option key={v} on={(current.effort ?? "") === v} onClick={() => save({ [kind]: { ...current, effort: v || null } })}>{v || "default"}</Option>
        ))}
      </Row>
    </>
  );
}

function Shortcut({ action, label, custom, save }: { action: Action; label: string; custom: Settings["shortcuts"]; save: Save }) {
  const [recording, setRecording] = useState(false);
  const [problem, setProblem] = useState("");
  const combos = bindings(custom);

  const record = (e: React.KeyboardEvent) => {
    if (!recording) return;
    if (e.key === "Tab") return setRecording(false);
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") return (setRecording(false), setProblem(""));
    const combo = comboOf(e);
    if (!combo) {
      if (!["Control", "Alt", "Shift", "Meta"].includes(e.key)) setProblem("Use Ctrl, Alt or an F key.");
      return;
    }
    const taken = ACTIONS.find((a) => a.id !== action && combos[a.id] === combo);
    if (taken) return setProblem(`Already used by “${taken.label}”.`);
    setRecording(false);
    setProblem("");
    void save({ shortcuts: { ...custom, [action]: combo } });
  };

  const reset = () => {
    const rest = { ...custom };
    delete rest[action];
    void save({ shortcuts: rest });
  };

  return (
    <Row label={label} wide>
      <button
        className={`opt mono ${recording ? "on" : ""}`}
        data-recording={recording ? "" : undefined}
        onClick={() => setRecording(true)}
        onBlur={() => (setRecording(false), setProblem(""))}
        onKeyDown={record}
      >
        {recording ? "press keys…" : combos[action]}
      </button>
      {custom[action] && <button className="btn sm ghost" onClick={reset}>Reset</button>}
      {problem && <span className="err">{problem}</span>}
    </Row>
  );
}

function Section({ title, hint, children }: { title: string; hint: string; children: React.ReactNode }) {
  return (
    <section style={{ display: "flex", flexDirection: "column", gap: 12 }}>
      <div>
        <h2 style={{ fontSize: 16 }}>{title}</h2>
        <span className="hint">{hint}</span>
      </div>
      {children}
    </section>
  );
}

function Row({ label, wide, children }: { label: string; wide?: boolean; children: React.ReactNode }) {
  return (
    <div className="row" style={{ gap: 12, alignItems: "flex-start" }}>
      <span className="muted" style={{ width: wide ? 260 : 120, flex: "none", fontSize: 13, lineHeight: "32px" }}>{label}</span>
      <div className="row" style={{ flexWrap: "wrap", gap: 6 }}>{children}</div>
    </div>
  );
}

function Option({ on, onClick, children }: { on: boolean; onClick: () => void; children: React.ReactNode }) {
  return <button className={`opt ${on ? "on" : ""}`} aria-pressed={on} onClick={onClick}>{children}</button>;
}

function Toggle({ on, onClick, children }: { on: boolean; onClick: () => void; children: React.ReactNode }) {
  return (
    <button className={`opt ${on ? "on" : ""}`} role="switch" aria-checked={on} onClick={onClick}>
      <span className="sw" aria-hidden />{children}
    </button>
  );
}
