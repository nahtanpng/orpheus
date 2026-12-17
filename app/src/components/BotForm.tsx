import { useState } from "react";
import { api, type Bot } from "../lib/ipc";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { EFFORTS } from "../store/board";
import { AvatarImage, GALLERY } from "./Sprite";
import { AgentIcon } from "./AgentIcon";
import { ModelChip } from "./ModelPicker";
import { CloseButton, Dialog } from "./ui";

const AGENTS = [
  { id: "claude", label: "Claude" },
  { id: "codex", label: "Codex" },
] as const;
const VALID = /^[A-Za-z0-9_][A-Za-z0-9_-]{0,39}$/;

export function BotForm(props: { bot?: Bot; onClose: () => void; onSaved: (name: string) => void; onDelete: () => void }) {
  const t = useT();
  const { bot } = props;
  const bots = useApp((s) => s.bots);
  const { fail, toast, reloadBots } = useApp.getState();
  const [name, setName] = useState(bot?.name ?? "");
  const [role, setRole] = useState(bot?.role ?? "");
  const [agent, setAgent] = useState<"claude" | "codex">(bot?.agent === "codex" ? "codex" : "claude");
  const [model, setModel] = useState(bot?.model ?? "");
  const [effort, setEffort] = useState(bot?.effort ?? "");
  const [avatar, setAvatar] = useState(bot?.avatar && GALLERY.includes(bot.avatar) ? bot.avatar : GALLERY[0]);
  const problem = !name
    ? ""
    : !VALID.test(name)
      ? t.botForm.invalidName
      : !bot && bots.some((b) => b.name === name)
        ? t.botForm.nameTaken
        : "";
  const ready = !!name && !problem;

  /** Each agent has its own models and efforts, so switching starts over from the defaults. */
  const pickAgent = (next: "claude" | "codex") => {
    if (next === agent) return;
    setAgent(next);
    setModel("");
    if (!EFFORTS[next].includes(effort)) setEffort("");
  };

  const save = () => {
    if (!ready) return;
    const spec = { name, role, agent, model: model || null, effort: EFFORTS[agent].includes(effort) ? effort : null, avatar };
    api
      .saveBot(spec, !bot)
      .then(reloadBots)
      .then(() => (toast({ text: texts().botForm.saved(name) }), props.onSaved(name)))
      .catch((e) => fail(e, texts().botForm.notSaved));
  };

  return (
    <Dialog label={bot ? t.botForm.configure : t.bots.new} width={720} top={64} onClose={props.onClose} onConfirm={save}>
      <div className="bhead">
        <span className="bavatar">
          <AvatarImage name={avatar} size={48} />
        </span>
        <div style={{ minWidth: 0, flex: 1 }}>
          <span className="hint">{bot ? t.botForm.configure : t.bots.new}</span>
          <h2 className="ell">bot:{name || t.botForm.namePlaceholder}</h2>
          <span className="muted ell" style={{ fontSize: 13, display: "block" }}>{role || t.botForm.noRole}</span>
        </div>
        <CloseButton onClick={props.onClose} />
      </div>
      <div className="dbody" style={{ gap: 24, padding: 24 }}>
        <div className="bgrid">
          <Field label={t.automations.name}>
            <span className={`bname ${problem ? "bad" : ""}`}>
              <span className="mono muted">bot:</span>
              <input value={name} placeholder="lume" readOnly={!!bot} autoFocus={!bot} aria-label={t.automations.name} onChange={(e) => setName(e.target.value)} />
            </span>
            {problem ? <span className="err">{problem}</span> : <span className="hint">{bot ? t.botForm.nameFixed : t.botForm.nameHint}</span>}
          </Field>
          <Field label={t.botForm.role}>
            <input className="field" value={role} maxLength={80} placeholder={t.botForm.rolePlaceholder} onChange={(e) => setRole(e.target.value)} />
            <span className="hint">{t.botForm.roleHint(!bot)}</span>
          </Field>
        </div>
        <Field label={t.botForm.avatar}>
          <div className="bavatars">
            {GALLERY.map((g) => (
              <button key={g} aria-label={g} aria-pressed={avatar === g} className={`av ${avatar === g ? "on" : ""}`} onClick={() => setAvatar(g)}>
                <AvatarImage name={g} size={48} />
              </button>
            ))}
          </div>
        </Field>
        <Field label={t.newTask.agent}>
          <div className="bagents">
            {AGENTS.map((a) => (
              <button key={a.id} type="button" aria-pressed={agent === a.id} className={`bagent ${agent === a.id ? "on" : ""}`} onClick={() => pickAgent(a.id)}>
                <span className="ic">
                  <AgentIcon kind={a.id} size={20} />
                </span>
                <span style={{ flex: 1, minWidth: 0 }}>
                  <b>{a.label}</b>
                  <span className="hint" style={{ display: "block" }}>{t.botForm.agents[a.id]}</span>
                </span>
                <span className="radio" />
              </button>
            ))}
          </div>
        </Field>
        <div className="bgrid">
          <Field label={t.models.model}>
            <ModelChip label={t.models.model} family={agent} value={model} onPick={setModel} icon full />
            <span className="hint">{t.botForm.modelHint}</span>
          </Field>
          <Field label={t.newTask.effort}>
            <div className="seg" role="group" aria-label={t.newTask.effort}>
              {["", ...EFFORTS[agent]].map((v) => (
                <button key={v} type="button" aria-pressed={effort === v} className={effort === v ? "on" : ""} onClick={() => setEffort(v)}>{v || t.newTask.default}</button>
              ))}
            </div>
            <span className="hint">{t.botForm.effortHint}</span>
          </Field>
        </div>
      </div>
      <div className="dfoot">
        {bot ? (
          <button className="btn danger" style={{ marginRight: "auto" }} onClick={props.onDelete}>{t.botForm.deleteBot}</button>
        ) : (
          <span className="hint" style={{ marginRight: "auto" }}>{t.botForm.createsFolder}</span>
        )}
        <button className="btn ghost" onClick={props.onClose}>{t.common.cancel}</button>
        <button className="btn white" disabled={!ready} onClick={save}>
          {bot ? t.common.save : t.bots.create}<span className="kbd">Ctrl Enter</span>
        </button>
      </div>
    </Dialog>
  );
}

export function DeleteBot({ bot, onClose }: { bot: Bot; onClose: () => void }) {
  const t = useT();
  const { fail, toast, reloadBots } = useApp.getState();
  const running = useApp((s) => Object.values(s.agents).filter((a) => a.bot === bot.name && a.state !== "exited").length);
  const remove = () =>
    api
      .removeBot(bot.name)
      .then(reloadBots)
      .then(() => (toast({ text: texts().botForm.deleted(bot.name) }), onClose()))
      .catch((e) => fail(e, texts().botForm.notDeleted));
  return (
    <Dialog label={t.botForm.deleteBot} width={460} top={200} onClose={onClose}>
      <div className="dhead">
        <div style={{ minWidth: 0, flex: 1 }}>
          <h2>{t.botForm.deleteTitle(bot.name)}</h2>
          <span className="muted" style={{ fontSize: 13 }}>{t.botForm.folderMoves}</span>
        </div>
        <CloseButton onClick={onClose} />
      </div>
      <div className="dbody">
        <div className="files">{bot.dir}</div>
        <span className="muted" style={{ fontSize: 13 }}>
          {t.botForm.whatStays}
          {running > 0 && ` ${t.botForm.keepRunning(running)}`}
        </span>
      </div>
      <div className="dfoot">
        <button className="btn ghost" onClick={onClose}>{t.common.cancel}</button>
        <button className="btn danger solid" onClick={remove}>{t.common.delete} {bot.name}</button>
      </div>
    </Dialog>
  );
}

function Field({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
      <span className="lbl">{label}</span>
      {children}
    </div>
  );
}
