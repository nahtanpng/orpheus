import { open as pickFiles } from "@tauri-apps/plugin-dialog";
import { Check, ChevronDown, ChevronRight, CircleDot, GitBranch, Paperclip, Pencil, Plus, Search, Shield, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { AgentIcon } from "../components/AgentIcon";
import { ModelChip, useCatalog } from "../components/ModelPicker";
import { Popover } from "../components/Popover";
import { addProject } from "../components/Sidebar";
import { Avatar } from "../components/Sprite";
import { CloseButton, Dialog } from "../components/ui";
import { type AgentKind, api, type Bot, type Branches, type Issue, type IssueRef, type ProjectSetup, type Runner } from "../lib/ipc";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useFileDrop } from "../lib/useFileDrop";
import { useApp } from "../store/app";
import { baseName, clock, KINDS, nearlyOut, PROVIDERS } from "../store/board";
import { effortsFor, type Family } from "../store/models";
import { baseRows, proposedBranch } from "../store/task";

type Entry = { who: string; model: string; effort: string };
type Mode = "one" | "race" | "coordinate";

const NEW_ENTRY: Entry = { who: "claude", model: "", effort: "" };

const toRunner = ({ who, model, effort }: Entry): Runner => ({
  ...(who.startsWith("bot:") ? { bot: who.slice(4) } : { kind: who as AgentKind }),
  model: model || undefined,
  effort: effort || undefined,
});

/** The text survives if the dialog closes or creation fails. */
let draft = "";
let draftIssue: { project: string; ref: IssueRef } | undefined;

/** What an agent choice (`claude`, `shell` or `bot:name`) runs, and what it gets when nothing is picked. */
function useAgent(who: string, saving: boolean) {
  const bots = useApp((s) => s.bots);
  const settings = useApp((s) => s.settings);
  const bot = who.startsWith("bot:") ? bots.find((b) => b.name === who.slice(4)) : undefined;
  const kind = bot?.agent ?? (who as AgentKind);
  const family: Family = kind === "codex" ? "codex" : "claude";
  const cheap = saving ? settings.saving[family] : { model: null, effort: null };
  return {
    bot,
    kind,
    family,
    name: bot?.name ?? KINDS.find(([k]) => k === who)?.[1] ?? who.replace("bot:", ""),
    model: cheap.model ?? bot?.model ?? settings[family].model,
    effort: cheap.effort ?? bot?.effort ?? settings[family].effort,
  };
}

export function NewTask() {
  const t = useT();
  const projects = useApp((s) => s.projects);
  const filter = useApp((s) => s.filter);
  const settings = useApp((s) => s.settings);
  const [project, setProject] = useState(filter ?? projects[projects.length - 1] ?? "");
  const [who, setWho] = useState<string>(() => useApp.getState().settings.default_agent);
  const [worktree, setWorktree] = useState(true);
  const [branches, setBranches] = useState<Branches>();
  /** `undefined` is the main branch, `""` the current commit. */
  const [base, setBase] = useState<string>();
  // Empty means "no choice": the bot's or the settings' value applies.
  const [model, setModel] = useState("");
  const [effort, setEffort] = useState("");
  /** `null` until a branch name is typed. */
  const [typed, setTyped] = useState<string | null>(null);
  const [saving, setSaving] = useState(settings.saving.enabled);
  const [mode, setMode] = useState<Mode>("one");
  const [autoFix, setAutoFix] = useState(settings.auto_fix.enabled);
  const [entries, setEntries] = useState<Entry[]>([NEW_ENTRY, NEW_ENTRY]);
  const maxRunners = saving ? 2 : 4;
  const runners = entries.slice(0, maxRunners);
  const [prompt, setPrompt] = useState(draft);
  const [missing, setMissing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [setup, setSetup] = useState<ProjectSetup>();
  const [linked, setLinked] = useState(draftIssue);
  const issue = linked?.project === project ? linked.ref : undefined;
  const link = (next?: { project: string; ref: IssueRef }) => {
    draftIssue = next;
    setLinked(next);
  };
  const write = (next: (text: string) => string) => {
    setPrompt((text) => (draft = next(text)));
    setMissing(false);
  };

  const agent = useAgent(who, saving);
  const usage = useApp((s) => s.usage);
  const out = nearlyOut(usage, agent.kind, Date.now());
  const shell = who === "shell";
  const racing = mode === "race";
  const coordinating = mode === "coordinate" && !shell;
  const terminal = shell && !racing;
  const isolated = racing || worktree;
  const fixing = !racing && !shell && worktree && autoFix;

  const field = useRef<HTMLTextAreaElement>(null);
  const drop = useFileDrop(field, write, !terminal);
  const attach = async () => {
    const picked = await pickFiles({ multiple: true });
    if (picked?.length) drop.insert(picked);
  };
  const fromIssue = ({ number, title, body, url }: Issue) => {
    write(() => [`#${number} ${title}`, body.trim(), url].filter(Boolean).join("\n\n"));
    setWorktree(true);
    link({ project, ref: { number, url } });
    field.current?.focus();
  };

  useEffect(() => {
    let stale = false;
    setSetup(undefined);
    // A broken file is reported when the task is created.
    if (project) api.projectSetup(project).then((s) => !stale && setSetup(s)).catch(() => {});
    return () => {
      stale = true;
    };
  }, [project]);
  useEffect(() => {
    let stale = false;
    setBase(undefined);
    setBranches(undefined);
    if (project) api.branches(project).then((b) => !stale && setBranches(b)).catch((e) => !stale && useApp.getState().fail(e, texts().newTask.branchesFailed));
    return () => {
      stale = true;
    };
  }, [project]);

  const close = () => useApp.setState({ modal: null });
  const choose = (next: string) => {
    setWho(next);
    // The bot's own model shows as the default; sending it would override token saving.
    setModel("");
    setEffort("");
  };
  const title = prompt.trim().split("\n")[0];
  const proposed = proposedBranch(prompt, issue, terminal);
  const baseBranch = base ?? branches?.default ?? "";
  const untrusted = isolated && setup && !setup.trusted ? setup : undefined;

  const create = async () => {
    if (busy || !project) return;
    if (!terminal && !title) return setMissing(true);
    setBusy(true);
    try {
      if (untrusted) {
        await api.trustProject(project, { setup: untrusted.setup, archive: untrusted.archive });
        setSetup({ ...untrusted, trusted: true });
      }
      // Ctrl+Enter can beat the branch list, and the core would start from what is checked out.
      const known = base ?? (branches ?? (await api.branches(project).catch(() => undefined)))?.default;
      const from = isolated ? known || undefined : undefined;
      const { apply, open, toast } = useApp.getState();
      if (racing) {
        const agents = await api.createRace({ project, prompt, saving, base_branch: from, issue, runners: runners.map(toRunner) });
        draft = "";
        link(undefined);
        agents.forEach((a) => apply({ type: "agent", agent: a }));
        useApp.setState({ modal: null, filter: null });
        open({ name: "board" });
        toast({ text: texts().newTask.raceStarted(agents.length) });
        return;
      }
      const botName = agent.bot?.name;
      const created = await api.createAgent({
        project,
        bot: botName,
        kind: botName ? undefined : (who as AgentKind),
        model: shell ? undefined : model,
        effort: shell ? undefined : effort,
        saving: shell ? undefined : saving,
        coordinator: coordinating,
        prompt: shell ? "" : prompt,
        worktree,
        branch: worktree ? typed?.trim() || undefined : undefined,
        base_branch: from,
        issue: shell ? undefined : issue,
        auto_fix: fixing,
      });
      draft = "";
      link(undefined);
      apply({ type: "agent", agent: created });
      if (shell) open({ name: "agent", id: created.id });
      else {
        useApp.setState({ modal: null, filter: null });
        open({ name: "board" });
        toast({ text: texts().newTask.created(botName ?? who, created.branch) });
      }
    } catch (e) {
      useApp.getState().fail(e, texts().newTask.notCreated);
      setBusy(false);
    }
  };

  const baseChip = branches && branches.all.length > 0 && (
    <BaseChip branches={branches} value={baseBranch} onPick={setBase} />
  );

  return (
    <Dialog label={t.newTask.title} width={760} top={64} onClose={close} onConfirm={create}>
      <div className="row" style={{ padding: "14px 14px 0 18px", gap: 10 }}>
        <ProjectChip projects={projects} value={project} onPick={setProject} />
        <span className="meta">/</span>
        <span style={{ fontWeight: 600 }}>{t.newTask.title}</span>
        <span style={{ marginLeft: "auto" }} />
        <CloseButton onClick={close} />
      </div>

      {terminal ? (
        <div className="row" style={{ gap: 16, padding: "28px 22px 30px" }}>
          <AgentIcon kind="shell" />
          <div style={{ display: "flex", flexDirection: "column", gap: 2 }}>
            <span style={{ fontSize: 16, fontWeight: 600 }}>{t.newTask.openTerminal}</span>
            <span className="meta">{t.newTask.openTerminalHint}</span>
          </div>
        </div>
      ) : (
        <div style={{ position: "relative", flex: "none", display: "flex", flexDirection: "column" }}>
          <textarea
            aria-label={t.newTask.describe}
            className="prompt composed"
            ref={field}
            onPaste={drop.onPaste}
            autoFocus
            placeholder={t.newTask.placeholder}
            value={prompt}
            onChange={(e) => write(() => e.target.value)}
          />
          {missing && <span className="err" style={{ padding: "0 22px 6px", fontSize: 13 }}>{t.newTask.missing}</span>}
          <div className="row" style={{ flexWrap: "wrap", gap: 4, padding: "0 18px 12px 12px" }}>
            {project && (issue ? (
              <>
                <span className="pick on"><CircleDot size={14} />#{issue.number}</span>
                <button type="button" className="btn sm ghost" aria-label={t.newTask.unlinkIssue} onClick={() => (link(undefined), field.current?.focus())}><X size={14} /></button>
                <span className="meta">{t.newTask.willClose}</span>
              </>
            ) : (
              <IssueChip key={project} project={project} onPick={fromIssue} />
            ))}
            <button type="button" className="pick quiet" onClick={() => void attach()}><Paperclip size={14} />{t.newTask.attach}</button>
            <span className="meta" style={{ marginLeft: "auto" }}>{t.newTask.dropOrPaste}</span>
          </div>
          {drop.over && (
            <div className="dropzone">
              <Paperclip size={16} />
              <div style={{ display: "flex", flexDirection: "column" }}>
                <span>{t.newTask.dropHere}</span>
                <span className="meta">{t.newTask.dropHint}</span>
              </div>
            </div>
          )}
        </div>
      )}

      <div className="options">
        <div className="line">
          <span className="what">{t.newTask.run}</span>
          {!racing && (
            <>
              <AgentChip value={who} onPick={choose} />
              {!shell && (
                <>
                  <ModelChip
                    key={agent.family}
                    family={agent.family}
                    value={model}
                    fallback={agent.model}
                    onPick={(next) => {
                      setModel(next);
                      setEffort("");
                    }}
                  />
                  <EffortChip
                    family={agent.family}
                    model={model || agent.model || ""}
                    value={effort}
                    fallback={agent.effort}
                    onPick={setEffort}
                    saving={{ on: saving, toggle: () => setSaving(!saving), brief: settings.saving.brief }}
                  />
                </>
              )}
            </>
          )}
          <ModeChip
            mode={coordinating ? "coordinate" : racing ? "race" : "one"}
            runners={runners.length}
            coordinate={!shell}
            autoFix={!racing && !shell && worktree ? { on: autoFix, toggle: () => setAutoFix(!autoFix) } : undefined}
            onPick={setMode}
          />
          {racing && (
            <>
              <Switch on={saving} onClick={() => setSaving(!saving)}>{t.newTask.saveTokens}</Switch>
              <span className="meta">{saving ? t.newTask.raceSavingOn : t.newTask.raceSavingOff}</span>
            </>
          )}
        </div>

        {coordinating && <div className="line sub"><span className="meta">{t.newTask.modes.coordinate.hint}</span></div>}
        {!racing && !shell && (fixing || saving) && (
          <div className="line sub">
            {fixing && <Switch on title={t.newTask.autoFixTitle} onClick={() => setAutoFix(false)}>{t.newTask.autoFix}</Switch>}
            {saving && (
              <>
                <Switch on onClick={() => setSaving(false)}>{t.newTask.saveTokens}</Switch>
                <span className="meta">{t.newTask.savingHint(settings.saving.brief)}</span>
              </>
            )}
          </div>
        )}

        {racing && (
          <>
            {runners.map((entry, i) => (
              <RunnerRow
                key={i}
                n={i + 1}
                entry={entry}
                saving={saving}
                change={(next) => setEntries(entries.map((e, j) => (j === i ? next : e)))}
                remove={entries.length > 2 ? () => setEntries(entries.filter((_, j) => j !== i)) : undefined}
              />
            ))}
            <div className="line">
              {entries.length < maxRunners && (
                <button type="button" className="pick" onClick={() => setEntries([...entries, NEW_ENTRY])}><Plus size={14} />{t.newTask.addRunner}</button>
              )}
              <span className="meta">{t.newTask.upTo(maxRunners)}</span>
            </div>
          </>
        )}
      </div>

      <div className="options">
        <div className="line">
          <span className="what">{t.newTask.in}</span>
          {racing ? (
            <>
              <span className="meta">{t.newTask.worktreeEach(!!baseChip)}</span>
              {baseChip}
              <span className="meta ell">{t.newTask.onRaceBranch}</span>
            </>
          ) : (
            <>
              <Switch on={worktree} onClick={() => setWorktree(!worktree)}>Worktree</Switch>
              {worktree ? (
                <>
                  {baseChip && <><span className="meta">{t.newTask.from}</span>{baseChip}<span className="meta">{t.newTask.to}</span></>}
                  <label className="branchname">
                    <input
                      aria-label={t.newTask.branchName}
                      className="mono"
                      spellCheck={false}
                      placeholder={proposed || t.newTask.namedFromTask}
                      size={Math.min(44, Math.max(4, (typed ?? (proposed || t.newTask.namedFromTask)).length))}
                      value={typed ?? proposed}
                      onChange={(e) => setTyped(e.target.value.replace(/\s/g, "-"))}
                      onBlur={() => !typed?.trim() && setTyped(null)}
                    />
                    <Pencil size={13} />
                  </label>
                </>
              ) : (
                <span className="meta ell">{t.newTask.currentBranch}{branches?.current && ` (${branches.current})`}</span>
              )}
            </>
          )}
        </div>
      </div>

      {untrusted && (
        <div className="options">
          <div className="row" style={{ alignItems: "flex-start" }}>
            <Shield size={16} />
            <span style={{ fontSize: 13 }}>{t.newTask.untrusted}</span>
          </div>
          <div className="cmd" style={{ maxHeight: 120, overflow: "auto" }}>
            {untrusted.setup && <div>setup: {untrusted.setup}</div>}
            {untrusted.archive && <div>archive: {untrusted.archive}</div>}
          </div>
        </div>
      )}

      {out && !shell && (
        <div className="options">
          <span className="err" role="status" style={{ fontSize: 13 }}>
            {t.newTask.planNearlyOut(PROVIDERS[agent.kind as keyof typeof PROVIDERS] ?? agent.name, out.label, Math.round(out.used_percent), clock(out.resets_at, Date.now()))}
          </span>
        </div>
      )}

      <div className="dfoot">
        <span className="meta ell">{!project ? t.newTask.chooseProjectFirst : racing ? t.newTask.pickWinner : shell ? t.newTask.terminalInFolder : t.newTask.willNotify(agent.bot?.name ?? who)}</span>
        <button type="button" className="btn white" disabled={!project || busy} onClick={create}>
          {busy ? t.newTask.creating : untrusted ? (racing ? t.newTask.trustRace : t.newTask.trustCreate) : racing ? t.newTask.startRace : t.newTask.create}<span className="kbd">Ctrl Enter</span>
        </button>
      </div>
    </Dialog>
  );
}

function Switch({ on, onClick, title, children }: { on: boolean; onClick: () => void; title?: string; children: React.ReactNode }) {
  return (
    <button type="button" className={`pick ${on ? "checked" : ""}`} role="switch" aria-checked={on} title={title} onClick={onClick}>
      <span className="sw" aria-hidden />{children}
    </button>
  );
}

/** A switch inside a panel, with what it does under its name. */
function SwitchItem({ on, onClick, label, hint }: { on: boolean; onClick: () => void; label: string; hint: string }) {
  return (
    <button type="button" data-item className={`item tall ${on ? "checked" : ""}`} role="switch" aria-checked={on} onClick={onClick}>
      <span className="sw" aria-hidden />
      <span className="stack"><span>{label}</span><span className="meta">{hint}</span></span>
    </button>
  );
}

function Item({ on, onClick, disabled, children }: { on?: boolean; onClick?: () => void; disabled?: boolean; children: React.ReactNode }) {
  return (
    <button type="button" data-item className="item" aria-pressed={on} disabled={disabled} onClick={onClick}>
      {children}
      {on && <Check size={14} className="tick" />}
    </button>
  );
}

/** The parent folder of a project, with the home folder shortened. */
const parentOf = (path: string) =>
  path
    .slice(0, Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")))
    .replace(/^\/(?:home|Users)\/[^/]+/, "~")
    .replace(/^[A-Za-z]:[\\/]Users[\\/][^\\/]+/, "~");

function ProjectChip({ projects, value, onPick }: { projects: string[]; value: string; onPick: (project: string) => void }) {
  const t = useT();
  const mark = (p: string) => <span className="pmark">{baseName(p)[0]?.toUpperCase()}</span>;
  return (
    <Popover label={t.newTask.project} width={320} title={value} chip={value ? <>{mark(value)}{baseName(value)}</> : t.newTask.chooseProject}>
      {(close) => (
        <div className="popbody">
          <span className="pophead">{t.newTask.project}</span>
          {projects.map((p) => (
            <Item key={p} on={p === value} onClick={() => (onPick(p), close())}>
              {mark(p)}
              <span className="name">{baseName(p)}</span>
              <span className="meta ell">{parentOf(p)}</span>
            </Item>
          ))}
          <hr />
          <Item
            onClick={async () => {
              close();
              const added = await addProject();
              if (added) onPick(added);
            }}
          >
            <Plus size={14} />{t.sidebar.addProject}…
          </Item>
        </div>
      )}
    </Popover>
  );
}

const agentOf = (bot: Bot) => KINDS.find(([k]) => k === bot.agent)?.[1] ?? bot.agent;

function AgentFace({ who }: { who: string }) {
  return who.startsWith("bot:") ? <Avatar bot={who.slice(4)} size={16} /> : <AgentIcon kind={who as AgentKind} />;
}

function AgentChip({ value, onPick, label, terminal = true }: { value: string; onPick: (who: string) => void; label?: string; terminal?: boolean }) {
  const t = useT();
  const bots = useApp((s) => s.bots);
  const name = value.startsWith("bot:") ? value.slice(4) : KINDS.find(([k]) => k === value)?.[1];
  return (
    <Popover label={label ?? t.newTask.agent} width={300} chip={<><AgentFace who={value} /><span className="ell">{name}</span></>}>
      {(close) => {
        const row = (who: string, text: string, hint?: string) => (
          <Item key={who} on={value === who} onClick={() => (onPick(who), close())}>
            <AgentFace who={who} />
            <span className="name">{text}</span>
            {hint && <span className="meta ell">{hint}</span>}
          </Item>
        );
        return (
          <div className="popbody">
            <span className="pophead">{t.newTask.runBy}</span>
            {row("claude", "Claude Code")}
            {row("codex", "Codex")}
            {([["gemini", "Gemini CLI"], ["opencode", "OpenCode"]] as const).map(([kind, text]) => (
              <Item key={kind} disabled>
                <AgentIcon kind={kind} />
                <span className="name">{text}</span>
                <span className="kbd tick">roadmap 9</span>
              </Item>
            ))}
            {terminal && row("shell", "Terminal", t.newTask.noPrompt)}
            {bots.length > 0 && (
              <>
                <hr />
                <span className="pophead">{t.sidebar.bots}</span>
                {bots.map((b) => row(`bot:${b.name}`, b.name, [b.role, agentOf(b)].filter(Boolean).join(" · ")))}
              </>
            )}
          </div>
        );
      }}
    </Popover>
  );
}

function EffortChip(props: {
  family: Family;
  /** The model that will run, `""` for the CLI's default. */
  model: string;
  value: string;
  fallback?: string | null;
  onPick: (effort: string) => void;
  label?: string;
  unset?: string;
  saving?: { on: boolean; toggle: () => void; brief: boolean };
}) {
  const t = useT();
  const { value, fallback, saving } = props;
  const levels = effortsFor(useCatalog(props.family), props.family, props.model);
  const unset = props.unset ?? (fallback ? t.newTask.defaultOf(fallback) : t.newTask.defaultEffort);
  return (
    <Popover label={props.label ?? t.newTask.effort} width={290} chip={value || unset}>
      {(close) => (
        <div className="popbody">
          <span className="pophead">{levels.length ? t.newTask.effortHead : t.newTask.noEfforts}</span>
          {["", ...levels].map((v) => (
            <Item key={v} on={value === v} onClick={() => (props.onPick(v), close())}>
              {v || (fallback ? t.newTask.defaultOf(fallback) : t.newTask.default)}
            </Item>
          ))}
          {saving && (
            <>
              <hr />
              <SwitchItem on={saving.on} onClick={saving.toggle} label={t.newTask.saveTokens} hint={t.newTask.savingHint(saving.brief)} />
            </>
          )}
        </div>
      )}
    </Popover>
  );
}

const MODES: Mode[] = ["one", "race", "coordinate"];

function ModeChip(props: { mode: Mode; runners: number; coordinate: boolean; autoFix?: { on: boolean; toggle: () => void }; onPick: (mode: Mode) => void }) {
  const t = useT();
  const chip = props.mode === "race" ? t.newTask.raceChip(props.runners) : t.newTask.modes[props.mode].name;
  return (
    <Popover label={t.newTask.howItRuns} width={340} chip={chip}>
      {(close) => (
        <div className="popbody">
          <span className="pophead">{t.newTask.howItRuns}</span>
          {MODES.filter((m) => m !== "coordinate" || props.coordinate).map((mode) => (
            <button key={mode} type="button" data-item className="item tall" aria-pressed={props.mode === mode} onClick={() => (props.onPick(mode), close())}>
              <span className="stack"><span>{t.newTask.modes[mode].name}</span><span className="meta">{t.newTask.modes[mode].hint}</span></span>
              {props.mode === mode && <Check size={14} className="tick" />}
            </button>
          ))}
          {props.autoFix && (
            <>
              <hr />
              <span className="pophead">{t.newTask.afterPr}</span>
              <SwitchItem on={props.autoFix.on} onClick={props.autoFix.toggle} label={t.newTask.autoFix} hint={t.newTask.autoFixHint} />
            </>
          )}
        </div>
      )}
    </Popover>
  );
}

function BaseChip({ branches, value, onPick }: { branches: Branches; value: string; onPick: (branch: string) => void }) {
  const t = useT();
  const shown = value || t.newTask.currentCommit;
  return (
    <Popover label={t.newTask.baseBranch} width={340} chip={<><GitBranch size={14} /><span className="mono ell">{shown}</span></>}>
      {(close) => <BasePanel branches={branches} value={value} onPick={(b) => (onPick(b), close())} />}
    </Popover>
  );
}

function BasePanel({ branches, value, onPick }: { branches: Branches; value: string; onPick: (branch: string) => void }) {
  const t = useT();
  const [query, setQuery] = useState("");
  const [all, setAll] = useState(false);
  const { top, older } = baseRows(branches, query, value);
  const showOlder = all || query.trim() !== "";
  const row = ({ name, note }: (typeof top)[number]) => (
    <Item key={name} on={name === value} onClick={() => onPick(name)}>
      <GitBranch size={14} />
      <span className="mono ell">{name}</span>
      {note && <span className="meta">{t.newTask.notes[note]}</span>}
    </Item>
  );
  return (
    <>
      <div className="popsearch">
        <Search size={14} />
        <input
          aria-label={t.newTask.searchBranches}
          placeholder={t.newTask.searchBranches}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || e.ctrlKey) return;
            e.preventDefault();
            const match = query.trim() ? (top[0] ?? older[0])?.name : value;
            if (match !== undefined) onPick(match);
          }}
        />
      </div>
      <div className="popbody">
        <span className="pophead">{t.newTask.startFrom}</span>
        {/* A detached HEAD is no branch, but a task can still start there. */}
        {!branches.current && !query.trim() && (
          <Item on={value === ""} onClick={() => onPick("")}>{t.newTask.currentCommit}</Item>
        )}
        {top.map(row)}
        {!top.length && !older.length && <p className="popnote">{t.newTask.noBranchMatch}</p>}
        {older.length > 0 && !query.trim() && (
          <>
            <hr />
            <button type="button" data-item className="item fold-item" aria-expanded={all} onClick={() => setAll(!all)}>
              {all ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
              {t.newTask.olderBranches(older.length)}
            </button>
          </>
        )}
        {showOlder && older.map(row)}
      </div>
    </>
  );
}

function IssueChip({ project, onPick }: { project: string; onPick: (issue: Issue) => void }) {
  const t = useT();
  return (
    <Popover label={t.newTask.fromIssue} width={440} className="pick quiet" caret={false} chip={<><CircleDot size={14} />{t.newTask.fromIssue}…</>}>
      {(close) => <IssuePanel project={project} onPick={(i) => (close(), onPick(i))} />}
    </Popover>
  );
}

function IssuePanel({ project, onPick }: { project: string; onPick: (issue: Issue) => void }) {
  const t = useT();
  const [search, setSearch] = useState("");
  const [issues, setIssues] = useState<Issue[]>();
  const [error, setError] = useState("");

  useEffect(() => {
    let stale = false;
    setIssues(undefined);
    setError("");
    const timer = setTimeout(
      () => api.issues(project, search).then((list) => !stale && setIssues(list)).catch((e) => !stale && setError(String(e))),
      search ? 300 : 0,
    );
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [project, search]);

  return (
    <>
      <div className="popsearch">
        <Search size={14} />
        <input
          aria-label={t.newTask.searchIssues}
          placeholder={t.newTask.searchOpenIssues}
          value={search}
          onChange={(e) => setSearch(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || e.ctrlKey) return;
            e.preventDefault();
            if (issues?.[0]) onPick(issues[0]);
          }}
        />
      </div>
      <div className="popbody">
        {error ? (
          <p className="popnote err" style={{ whiteSpace: "pre-wrap" }}>{error}</p>
        ) : !issues ? (
          <p className="popnote">{t.newTask.askingGitHub}</p>
        ) : issues.length === 0 ? (
          <p className="popnote">{t.newTask.noIssues}</p>
        ) : (
          issues.map((i) => (
            <Item key={i.number} onClick={() => onPick(i)}>
              <span className="mono meta">#{i.number}</span>
              <span className="ell">{i.title}</span>
              {i.labels.length > 0 && <span className="meta ell">{i.labels.join(", ")}</span>}
            </Item>
          ))
        )}
      </div>
    </>
  );
}

function RunnerRow({ n, entry, saving, change, remove }: { n: number; entry: Entry; saving: boolean; change: (e: Entry) => void; remove?: () => void }) {
  const t = useT();
  const agent = useAgent(entry.who, saving);
  return (
    <div className="line runner">
      <span className="meta" style={{ width: 14, flex: "none" }}>{n}</span>
      <AgentChip label={t.newTask.agentOfRunner(n)} terminal={false} value={entry.who} onPick={(who) => change({ who, model: "", effort: "" })} />
      <ModelChip
        key={agent.family}
        label={t.newTask.modelOfRunner(n)}
        icon
        wide
        family={agent.family}
        value={entry.model}
        fallback={agent.model}
        onPick={(model) => change({ ...entry, model, effort: "" })}
      />
      <EffortChip
        label={t.newTask.effortOfRunner(n)}
        unset={agent.effort ? t.newTask.defaultOf(agent.effort) : t.newTask.effortUnset}
        family={agent.family}
        model={entry.model || agent.model || ""}
        value={entry.effort}
        fallback={agent.effort}
        onPick={(effort) => change({ ...entry, effort })}
      />
      {remove && (
        <button
          type="button"
          className="btn sm ghost"
          aria-label={t.newTask.removeRunner(n)}
          onClick={(e) => {
            // The focus would leave the dialog with the row, and Esc with it.
            e.currentTarget.closest<HTMLElement>(".dialog")?.focus();
            remove();
          }}
        >
          <X size={14} />
        </button>
      )}
    </div>
  );
}
