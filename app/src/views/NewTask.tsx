import { Plus, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { addProject } from "../components/Sidebar";
import { Avatar } from "../components/Sprite";
import { CloseButton, Dialog } from "../components/ui";
import { useFileDrop } from "../lib/useFileDrop";
import { type AgentKind, api, type Issue, type IssueRef, type ProjectSetup, type Runner } from "../lib/ipc";
import { useApp } from "../store/app";
import { baseName, EFFORTS, KINDS, slugify } from "../store/board";

type Entry = { who: string; model: string; effort: string };

const toRunner = ({ who, model, effort }: Entry): Runner => ({
  ...(who.startsWith("bot:") ? { bot: who.slice(4) } : { kind: who as AgentKind }),
  model: model.trim() || undefined,
  effort: effort || undefined,
});

/** The text survives if the dialog closes or creation fails. */
let draft = "";
let draftIssue: { project: string; ref: IssueRef } | undefined;

export function NewTask() {
  const projects = useApp((s) => s.projects);
  const bots = useApp((s) => s.bots);
  const filter = useApp((s) => s.filter);
  const [project, setProject] = useState(filter ?? projects[projects.length - 1] ?? "");
  const [who, setWho] = useState<string>(() => useApp.getState().settings.default_agent);
  const [worktree, setWorktree] = useState(true);
  // Empty means "no choice": the bot's or the settings' value applies.
  const [branches, setBranches] = useState<{ all: string[]; current: string | null }>({ all: [], current: null });
  const [base, setBase] = useState("");
  const [model, setModel] = useState("");
  const [effort, setEffort] = useState("");
  const settings = useApp((s) => s.settings);
  const [saving, setSaving] = useState(settings.saving.enabled);
  const [racing, setRacing] = useState(false);
  const [coordinating, setCoordinating] = useState(false);
  const [autoFix, setAutoFix] = useState(settings.auto_fix.enabled);
  const [entries, setEntries] = useState<Entry[]>([
    { who: "claude", model: "", effort: "" },
    { who: "claude", model: "", effort: "" },
  ]);
  const maxRunners = saving ? 2 : 4;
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
  const fromIssue = ({ number, title, body, url }: Issue) => {
    draft = [`#${number} ${title}`, body.trim(), url].filter(Boolean).join("\n\n");
    setPrompt(draft);
    setMissing(false);
    setWorktree(true);
    link({ project, ref: { number, url } });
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
    setBase("");
    setBranches({ all: [], current: null });
    if (project) api.branches(project).then((b) => !stale && setBranches(b)).catch(() => {});
    return () => {
      stale = true;
    };
  }, [project]);
  const close = () => useApp.setState({ modal: null });
  const bot = who.startsWith("bot:") ? who.slice(4) : undefined;
  const shell = who === "shell";
  const chosenBot = bots.find((b) => b.name === bot);
  const kind = chosenBot?.agent ?? (who as AgentKind);
  const family = kind === "codex" ? "codex" : "claude";
  const cheap = saving ? settings.saving[family] : { model: null, effort: null };
  const fallback = cheap.model ?? chosenBot?.model ?? settings[family].model;
  const fallbackEffort = cheap.effort ?? chosenBot?.effort ?? settings[family].effort;

  const choose = (next: string) => {
    setWho(next);
    // The bot's own model shows as the default; sending it would override token saving.
    setModel("");
    setEffort("");
  };
  const title = prompt.trim().split("\n")[0];
  const field = useRef<HTMLTextAreaElement>(null);
  const drop = useFileDrop(field, (next) => {
    setPrompt((text) => (draft = next(text)));
    setMissing(false);
  });
  const branch = issue ? `issue-${issue.number}-${slugify(title.replace(`#${issue.number} `, ""))}` : slugify(title || (shell ? "terminal" : ""));
  const untrusted = (racing || worktree) && setup && !setup.trusted ? setup : undefined;

  const create = async () => {
    if (busy || !project) return;
    if ((racing || !shell) && !title) return setMissing(true);
    setBusy(true);
    try {
      if (untrusted) {
        await api.trustProject(project, { setup: untrusted.setup, archive: untrusted.archive });
        setSetup({ ...untrusted, trusted: true });
      }
      if (racing) {
        const agents = await api.createRace({
          project,
          prompt,
          saving,
          base_branch: base || undefined,
          issue,
          runners: entries.slice(0, maxRunners).map(toRunner),
        });
        draft = "";
        link(undefined);
        const { apply, open, toast } = useApp.getState();
        agents.forEach((agent) => apply({ type: "agent", agent }));
        useApp.setState({ modal: null, filter: null });
        open({ name: "board" });
        toast({ text: `Race started with ${agents.length} agents.` });
        return;
      }
      const agent = await api.createAgent({
        project,
        bot,
        kind: bot ? undefined : (who as AgentKind),
        model: shell ? undefined : model,
        effort: shell ? undefined : effort,
        saving: shell ? undefined : saving,
        coordinator: !shell && coordinating,
        prompt: shell ? "" : prompt,
        worktree,
        base_branch: worktree ? base || undefined : undefined,
        issue: shell ? undefined : issue,
        auto_fix: !shell && worktree && autoFix,
      });
      draft = "";
      link(undefined);
      const { apply, open, toast } = useApp.getState();
      apply({ type: "agent", agent });
      if (shell) open({ name: "agent", id: agent.id });
      else {
        useApp.setState({ modal: null, filter: null });
        open({ name: "board" });
        toast({ text: `Task created. ${bot ?? who} started${agent.branch ? ` on ${agent.branch}` : ""}.` });
      }
    } catch (e) {
      useApp.getState().fail(e, "The task was not created");
      setBusy(false);
    }
  };

  return (
    <Dialog label="New task" width={640} onClose={close} onConfirm={create}>
      <div className="row" style={{ padding: "16px 20px 0" }}>
        <span style={{ fontWeight: 600 }}>New task</span>
        <span style={{ marginLeft: "auto" }} />
        <CloseButton onClick={close} />
      </div>
      {(racing || !shell) && (
        <textarea
          aria-label="Describe the task"
          className={`prompt ${drop.over ? "dropping" : ""}`}
          ref={field}
          onPaste={drop.onPaste}
          rows={5}
          autoFocus
          placeholder="What do you want done? The first line becomes the card title."
          value={prompt}
          onChange={(e) => {
            draft = e.target.value;
            setPrompt(e.target.value);
            setMissing(false);
          }}
        />
      )}
      {missing && <span className="err" style={{ padding: "0 22px", fontSize: 13 }}>Write what needs to be done to create the task.</span>}
      <div style={{ padding: "12px 20px 16px", display: "flex", flexDirection: "column", gap: 12, borderTop: "1px solid var(--line)", marginTop: shell ? 12 : 0 }}>
        <Row label="Project">
          {projects.map((p) => (
            <button key={p} title={p} className={`opt ${project === p ? "on" : ""}`} aria-pressed={project === p} onClick={() => setProject(p)}>
              <span className="pmark">{baseName(p)[0]?.toUpperCase()}</span>{baseName(p)}
            </button>
          ))}
          <button className="opt" onClick={async () => setProject((await addProject()) ?? project)}><Plus size={14} />Add</button>
        </Row>
        {project && (racing || !shell) && (
          <Row label="Issue">
            {issue ? (
              <>
                <span className="opt on">#{issue.number}</span>
                <button className="btn sm ghost" aria-label="Unlink the issue" onClick={() => link(undefined)}><X size={14} /></button>
                <span className="meta" style={{ lineHeight: "32px" }}>the pull request will close it</span>
              </>
            ) : (
              <IssuePicker key={project} project={project} onPick={fromIssue} />
            )}
          </Row>
        )}
        <Row label="Mode">
          <button className={`opt ${racing ? "on" : ""}`} role="switch" aria-checked={racing} onClick={() => (setRacing(!racing), setCoordinating(false))}>
            <span className="sw" aria-hidden />Race
          </button>
          {!shell && (
            <button className={`opt ${coordinating && !racing ? "on" : ""}`} role="switch" aria-checked={coordinating && !racing} onClick={() => (setCoordinating(!coordinating), setRacing(false))}>
              <span className="sw" aria-hidden />Coordinate
            </button>
          )}
          {!racing && !shell && worktree && (
            <button className={`opt ${autoFix ? "on" : ""}`} role="switch" aria-checked={autoFix} title="Send failing checks and review comments of the pull request without being asked" onClick={() => setAutoFix(!autoFix)}>
              <span className="sw" aria-hidden />Auto-fix CI
            </button>
          )}
          {coordinating && !racing && !shell && <span className="meta" style={{ lineHeight: "32px" }}>splits the task between worker agents and reports back</span>}
          {racing && <span className="meta" style={{ lineHeight: "32px" }}>the same task on several agents; you keep one diff</span>}
        </Row>
        {racing ? (
          <>
            <Row label="Runners">
              <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                {entries.slice(0, maxRunners).map((entry, i) => (
                  <RunnerRow
                    key={i}
                    n={i + 1}
                    entry={entry}
                    bots={bots.map((b) => b.name)}
                    change={(next) => setEntries(entries.map((e, j) => (j === i ? next : e)))}
                    remove={entries.length > 2 ? () => setEntries(entries.filter((_, j) => j !== i)) : undefined}
                  />
                ))}
                <datalist id="claude-models">
                  {["opus", "sonnet", "haiku"].map((m) => <option key={m} value={m} />)}
                </datalist>
                {entries.length < maxRunners && (
                  <button className="opt" style={{ alignSelf: "flex-start" }} onClick={() => setEntries([...entries, { who: "claude", model: "", effort: "" }])}>
                    <Plus size={14} />Add runner
                  </button>
                )}
              </div>
            </Row>
            <Row label="Tokens">
              <button className={`opt ${saving ? "on" : ""}`} role="switch" aria-checked={saving} onClick={() => setSaving(!saving)}>
                <span className="sw" aria-hidden />Save tokens
              </button>
              {saving && <span className="meta" style={{ lineHeight: "32px" }}>2 runners at most · cheaper model unless you pick one</span>}
            </Row>
          </>
        ) : (
          <>
        <Row label="Run by">
          {KINDS.map(([kind, label]) => (
            <button key={kind} className={`opt ${who === kind ? "on" : ""}`} aria-pressed={who === kind} onClick={() => choose(kind)}>{label}</button>
          ))}
          {bots.map((b) => (
            <button key={b.name} className={`opt ${bot === b.name ? "on" : ""}`} aria-pressed={bot === b.name} onClick={() => choose(`bot:${b.name}`)}>
              <Avatar bot={b.name} size={16} />{b.name}
            </button>
          ))}
        </Row>
        {!shell && (
          <>
            <Row label="Model">
              {family === "claude" &&
                ["", "opus", "sonnet", "haiku"].map((m) => (
                  <button key={m} className={`opt ${model === m ? "on" : ""}`} aria-pressed={model === m} onClick={() => setModel(m)}>
                    {m || (fallback ? `default (${fallback})` : "default")}
                  </button>
                ))}
              <input
                aria-label="Model name"
                className="field mono"
                style={{ height: 32, width: 220 }}
                placeholder={family === "claude" ? "other model…" : fallback ? `default (${fallback})` : "default model"}
                value={family === "claude" && ["opus", "sonnet", "haiku"].includes(model) ? "" : model}
                onChange={(e) => setModel(e.target.value)}
              />
            </Row>
            <Row label="Tokens">
              <button className={`opt ${saving ? "on" : ""}`} role="switch" aria-checked={saving} onClick={() => setSaving(!saving)}>
                <span className="sw" aria-hidden />Save tokens
              </button>
              {saving && <span className="meta" style={{ lineHeight: "32px" }}>cheaper model{settings.saving.brief && " · short answers"}</span>}
            </Row>
            <Row label="Effort">
              {["", ...EFFORTS[family]].map((v) => (
                <button key={v} className={`opt ${effort === v ? "on" : ""}`} aria-pressed={effort === v} onClick={() => setEffort(v)}>
                  {v || (fallbackEffort ? `default (${fallbackEffort})` : "default")}
                </button>
              ))}
            </Row>
          </>
        )}
          </>
        )}
        <Row label="Isolation">
          {!racing && (
            <button className={`opt ${worktree ? "on" : ""}`} role="switch" aria-checked={worktree} onClick={() => setWorktree(!worktree)}>
              <span className="sw" aria-hidden />Separate worktree
            </button>
          )}
          {(racing || worktree) && branches.all.length > 0 && (
            <label className="row meta" style={{ gap: 6 }}>
              from
              <select aria-label="Base branch" className="field mono" style={{ height: 32, maxWidth: 200 }} value={base} onChange={(e) => setBase(e.target.value)}>
                <option value="">{branches.current ?? "current commit"}</option>
                {branches.all.filter((b) => b !== branches.current).map((b) => (
                  <option key={b} value={b}>{b}</option>
                ))}
              </select>
            </label>
          )}
          <span className="meta ell">{racing ? `a worktree each, on race/${slugify(title)}-n` : worktree ? `branch ${branch}` : "runs directly on the current branch"}</span>
        </Row>
        {untrusted && (
          <Row label="Commands">
            <div style={{ display: "flex", flexDirection: "column", gap: 4, minWidth: 0 }}>
              <span className="meta">.orpheus.toml of this project runs these on your machine. Read them before going on.</span>
              {untrusted.setup && <code className="mono" style={{ whiteSpace: "pre-wrap", wordBreak: "break-all" }}>setup: {untrusted.setup}</code>}
              {untrusted.archive && <code className="mono" style={{ whiteSpace: "pre-wrap", wordBreak: "break-all" }}>archive: {untrusted.archive}</code>}
            </div>
          </Row>
        )}
      </div>
      <div className="row" style={{ padding: "12px 20px", borderTop: "1px solid var(--line)", background: "var(--s2)" }}>
        <span className="meta ell">{!project ? "Choose a project." : racing ? "You pick the winner when they finish." : shell ? "A terminal in the task folder." : `You will be notified when ${bot ?? who} needs you.`}</span>
        <span style={{ marginLeft: "auto" }} />
        <button className="btn white" disabled={!project || busy} onClick={create}>
          {busy ? "Creating…" : untrusted ? (racing ? "Trust and start race" : "Trust and create task") : racing ? "Start race" : "Create task"}<span className="kbd">Ctrl Enter</span>
        </button>
      </div>
    </Dialog>
  );
}

function IssuePicker({ project, onPick }: { project: string; onPick: (issue: Issue) => void }) {
  const [open, setOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [issues, setIssues] = useState<Issue[]>();
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open) return;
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
  }, [project, search, open]);

  if (!open) return <button className="opt" onClick={() => setOpen(true)}>From an issue…</button>;
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 6, width: 460 }}>
      <input aria-label="Search issues" className="field" autoFocus placeholder="Search open issues" value={search} onChange={(e) => setSearch(e.target.value)} />
      {error ? (
        <span className="err" style={{ fontSize: 13, whiteSpace: "pre-wrap" }}>{error}</span>
      ) : !issues ? (
        <span className="meta">Asking GitHub…</span>
      ) : issues.length === 0 ? (
        <span className="meta">No open issues found.</span>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: 2, maxHeight: 160, overflow: "auto" }}>
          {issues.map((i) => (
            <button key={i.number} className="btn sm ghost" style={{ justifyContent: "flex-start", flex: "none" }} onClick={() => onPick(i)}>
              <span className="mono">#{i.number}</span>
              <span className="ell">{i.title}</span>
              {i.labels.length > 0 && <span className="meta ell">{i.labels.join(", ")}</span>}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function RunnerRow({ n, entry, bots, change, remove }: { n: number; entry: Entry; bots: string[]; change: (e: Entry) => void; remove?: () => void }) {
  const bot = useApp((s) => s.bots.find((b) => `bot:${b.name}` === entry.who));
  const family = (bot?.agent ?? entry.who) === "codex" ? "codex" : "claude";
  return (
    <div className="row" style={{ gap: 6 }}>
      <select aria-label={`Runner ${n}`} className="field mono" style={{ height: 32, width: 140 }} value={entry.who} onChange={(e) => change({ who: e.target.value, model: "", effort: "" })}>
        <option value="claude">Claude</option>
        <option value="codex">Codex</option>
        {bots.map((b) => <option key={b} value={`bot:${b}`}>{b}</option>)}
      </select>
      <input aria-label={`Model of runner ${n}`} className="field mono" style={{ height: 32, width: 160 }} placeholder="default model" list={family === "claude" ? "claude-models" : undefined} value={entry.model} onChange={(e) => change({ ...entry, model: e.target.value })} />
      <select aria-label={`Effort of runner ${n}`} className="field mono" style={{ height: 32, width: 110 }} value={entry.effort} onChange={(e) => change({ ...entry, effort: e.target.value })}>
        <option value="">effort</option>
        {EFFORTS[family].map((v) => <option key={v} value={v}>{v}</option>)}
      </select>
      {remove && <button className="btn sm ghost" aria-label={`Remove runner ${n}`} onClick={remove}><X size={14} /></button>}
    </div>
  );
}

function Row({ label, children }: { label: string; children: React.ReactNode }) {
  return (
    <div className="row" style={{ gap: 12, alignItems: "flex-start" }}>
      <span className="muted" style={{ width: 96, flex: "none", fontSize: 13, lineHeight: "32px" }}>{label}</span>
      <div className="row" style={{ flexWrap: "wrap", gap: 6 }}>{children}</div>
    </div>
  );
}
