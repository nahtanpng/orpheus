import { Plus } from "lucide-react";
import { useEffect, useState } from "react";
import { addProject } from "../components/Sidebar";
import { Avatar } from "../components/Sprite";
import { CloseButton, Dialog } from "../components/ui";
import { type AgentKind, api } from "../lib/ipc";
import { useApp } from "../store/app";
import { baseName, EFFORTS, KINDS, slugify } from "../store/board";

/** The text survives if the dialog closes or creation fails. */
let draft = "";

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
  const [prompt, setPrompt] = useState(draft);
  const [missing, setMissing] = useState(false);
  const [busy, setBusy] = useState(false);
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

  const create = async () => {
    if (busy || !project) return;
    if (!shell && !title) return setMissing(true);
    setBusy(true);
    try {
      const agent = await api.createAgent({
        project,
        bot,
        kind: bot ? undefined : (who as AgentKind),
        model: shell ? undefined : model,
        effort: shell ? undefined : effort,
        saving: shell ? undefined : saving,
        prompt: shell ? "" : prompt,
        worktree,
        base_branch: worktree ? base || undefined : undefined,
      });
      draft = "";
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
      {!shell && (
        <textarea
          aria-label="Describe the task"
          className="prompt"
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
        <Row label="Isolation">
          <button className={`opt ${worktree ? "on" : ""}`} role="switch" aria-checked={worktree} onClick={() => setWorktree(!worktree)}>
            <span className="sw" aria-hidden />Separate worktree
          </button>
          {worktree && branches.all.length > 0 && (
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
          <span className="meta ell">{worktree ? `branch ${slugify(title || (shell ? "terminal" : ""))}` : "runs directly on the current branch"}</span>
        </Row>
      </div>
      <div className="row" style={{ padding: "12px 20px", borderTop: "1px solid var(--line)", background: "var(--s2)" }}>
        <span className="meta ell">{!project ? "Choose a project." : shell ? "A terminal in the task folder." : `You will be notified when ${bot ?? who} needs you.`}</span>
        <span style={{ marginLeft: "auto" }} />
        <button className="btn white" disabled={!project || busy} onClick={create}>
          {busy ? "Creating…" : "Create task"}<span className="kbd">Ctrl Enter</span>
        </button>
      </div>
    </Dialog>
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
