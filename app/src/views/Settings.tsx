import { open as pickFolder } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { api, type Settings } from "../lib/ipc";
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

function AgentRows({ kind, settings, save }: { kind: "claude" | "codex"; settings: Settings; save: Save }) {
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
