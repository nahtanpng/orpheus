import { open as pickFolder } from "@tauri-apps/plugin-dialog";
import { ArrowLeft, Bell, Bot, Clock, Code, DollarSign, GitBranch, Keyboard, Languages, type LucideIcon, MinusCircle, Search, UserRound, Wrench, X } from "lucide-react";
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { AgentIcon } from "../components/AgentIcon";
import { ConfirmDialog } from "../components/ConfirmDialog";
import { ModelChip, useCatalog } from "../components/ModelPicker";
import { ToolsStatus } from "../components/ToolsStatus";
import { api, type EditorProgress, type EditorStatus, type FoundEditor, type Price, type Settings } from "../lib/ipc";
import { type Copy, t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { KINDS } from "../store/board";
import { effortsFor } from "../store/models";
import { type Action, ACTIONS, bindings, comboOf } from "../store/shortcuts";

type Save = (change: Partial<Settings>) => Promise<unknown>;
type PageId = keyof Copy["settings"]["pages"];

type Page = { id: PageId; icon: LucideIcon; soon?: boolean };

const PAGES: Page[] = [
  { id: "agents", icon: Bot },
  { id: "accounts", icon: UserRound, soon: true },
  { id: "saving", icon: MinusCircle },
  { id: "autofix", icon: Wrench },
  { id: "workers", icon: Clock },
  { id: "worktrees", icon: GitBranch },
  { id: "editor", icon: Code },
  { id: "language", icon: Languages },
  { id: "notifications", icon: Bell },
  { id: "shortcuts", icon: Keyboard },
  { id: "prices", icon: DollarSign },
];

const GROUPS: [keyof Copy["settings"]["groups"], PageId[]][] = [
  ["agents", ["agents", "accounts"]],
  ["tasks", ["saving", "autofix", "workers", "worktrees", "editor"]],
  ["app", ["language", "notifications", "shortcuts", "prices"]],
];

/** Every row the search can reach. `id` matches the row's `data-setting`. */
type Row = { id: string; page: PageId; label: string; words: string };

function indexOf(t: Copy): Row[] {
  const rows = t.settings.index;
  const row = (id: keyof typeof rows, page: PageId): Row => ({ id, page, label: rows[id][0], words: rows[id][1] });
  return [
    row("default-agent", "agents"),
    row("claude-model", "agents"),
    row("claude-effort", "agents"),
    row("codex-model", "agents"),
    row("codex-effort", "agents"),
    row("saving-default", "saving"),
    row("saving-brief", "saving"),
    row("cheap-explore", "saving"),
    row("saving-claude-model", "saving"),
    row("saving-claude-effort", "saving"),
    row("saving-codex-model", "saving"),
    row("saving-codex-effort", "saving"),
    row("saving-messages", "saving"),
    row("saving-agents", "saving"),
    row("autofix-default", "autofix"),
    row("autofix-minutes", "autofix"),
    row("workers-waiting", "workers"),
    row("workers-quiet", "workers"),
    row("workers-claude-model", "workers"),
    row("workers-claude-effort", "workers"),
    row("workers-codex-model", "workers"),
    row("workers-codex-effort", "workers"),
    row("worktrees-folder", "worktrees"),
    row("editor-command", "editor"),
    row("editor-server", "editor"),
    row("language", "language"),
    row("notify-needs", "notifications"),
    row("notify-done", "notifications"),
    ...ACTIONS.map((a): Row => ({ id: `shortcut-${a.id}`, page: "shortcuts", label: t.shortcuts[a.id], words: t.settings.shortcutWords })),
    row("prices-custom", "prices"),
  ];
}

function matches(query: string, t: Copy) {
  const terms = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (terms.length === 0) return [];
  return indexOf(t).filter((r) => {
    const hay = `${r.label} ${r.words} ${t.settings.pages[r.page].title}`.toLowerCase();
    return terms.every((term) => hay.includes(term));
  });
}

export function SettingsView() {
  const t = useT();
  const settings = useApp((s) => s.settings);
  const { fail, apply, open } = useApp.getState();
  const [page, setPage] = useState<PageId>("agents");
  const [query, setQuery] = useState("");
  const [cursor, setCursor] = useState(0);
  const [hit, setHit] = useState<string | null>(null);
  const body = useRef<HTMLDivElement>(null);

  const save: Save = (change) =>
    api
      .saveSettings({ ...useApp.getState().settings, ...change })
      .then((saved) => apply({ type: "settings", settings: saved }))
      .catch((e) => fail(e, texts().settings.notSaved));

  const results = useMemo(() => matches(query, t), [query, t]);
  const searching = query.trim() !== "";
  const shown = searching && results.length > 0 ? results : null;

  // Show the matched row: open its page, outline it and scroll to it.
  useEffect(() => {
    if (!hit) return;
    const row = body.current?.querySelector(`[data-setting="${hit}"]`);
    row?.scrollIntoView({ block: "center" });
  }, [hit, page]);

  const go = (id: PageId) => {
    setPage(id);
    setHit(null);
    body.current?.scrollTo({ top: 0 });
  };
  const choose = (r: Row) => {
    setPage(r.page);
    setHit(r.id);
  };
  const clear = () => {
    setQuery("");
    setCursor(0);
  };

  const onSearchKey = (e: React.KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      if (query) clear();
      else (e.currentTarget as HTMLElement).blur();
    } else if (shown && e.key === "ArrowDown") {
      e.preventDefault();
      setCursor((c) => Math.min(c + 1, shown.length - 1));
    } else if (shown && e.key === "ArrowUp") {
      e.preventDefault();
      setCursor((c) => Math.max(c - 1, 0));
    } else if (shown && e.key === "Enter") {
      e.preventDefault();
      choose(shown[Math.min(cursor, shown.length - 1)]);
    }
  };

  const current = PAGES.find((p) => p.id === page)!;
  const ctx = { settings, save, hit };

  return (
    <div className="page" style={{ flex: 1, minWidth: 0 }}>
      <nav aria-label={t.settings.title} className="setnav">
        <button type="button" className="btn ghost" style={{ justifyContent: "flex-start", padding: "0 8px", alignSelf: "flex-start" }} onClick={() => open({ name: "board" })}>
          <ArrowLeft size={14} aria-hidden />{t.settings.back}
        </button>
        <h1 style={{ fontSize: 18, fontWeight: 600, padding: "0 8px" }}>{t.settings.title}</h1>
        <div role="search" className="setsearch">
          <Search size={14} aria-hidden style={{ color: "var(--faint)" }} />
          <input
            aria-label={t.settings.search}
            placeholder={t.settings.search}
            value={query}
            onChange={(e) => (setQuery(e.target.value), setCursor(0))}
            onKeyDown={onSearchKey}
          />
          {query && (
            <button type="button" className="btn sm ghost" aria-label={t.settings.clearSearch} style={{ height: 24, padding: "0 4px" }} onClick={clear}>
              <X size={13} aria-hidden />
            </button>
          )}
        </div>
        {searching ? (
          shown ? (
            <div style={{ display: "flex", flexDirection: "column", gap: 2, minWidth: 0 }} role="listbox" aria-label={t.settings.results}>
              <span className="meta" style={{ padding: "0 10px" }}>
                {t.settings.resultCount(shown.length)}
              </span>
              {shown.map((r, i) => (
                <button
                  key={r.id}
                  type="button"
                  role="option"
                  aria-selected={i === cursor}
                  className={`hitrow ${i === cursor ? "on" : ""}`}
                  onMouseEnter={() => setCursor(i)}
                  onClick={() => choose(r)}
                >
                  <span>{r.label}</span>
                  <span className="meta">{t.settings.pages[r.page].title}</span>
                </button>
              ))}
            </div>
          ) : (
            <span className="hint" style={{ padding: "0 10px" }}>{t.settings.noMatch(query.trim())}</span>
          )
        ) : (
          GROUPS.map(([group, ids]) => (
            <div key={group} style={{ display: "flex", flexDirection: "column", gap: 2, minWidth: 0 }}>
              <span className="grp">{t.settings.groups[group]}</span>
              {ids.map((id) => {
                const p = PAGES.find((x) => x.id === id)!;
                return (
                  <button key={id} type="button" className={`nav ${page === id ? "on" : ""}`} aria-current={page === id ? "page" : undefined} onClick={() => go(id)}>
                    <p.icon size={15} aria-hidden />
                    {t.settings.pages[id].title}
                    {p.soon && <span className="kbd" style={{ marginLeft: "auto" }}>{t.settings.comingTag}</span>}
                  </button>
                );
              })}
            </div>
          ))
        )}
      </nav>
      <main className="shell" style={{ margin: "8px 8px 8px 0" }}>
        {searching && !shown ? (
          <div className="empty" style={{ margin: 32, border: 0 }}>
            <span style={{ color: "var(--muted)" }}>{t.settings.noMatch(query.trim())}</span>
            <button type="button" className="btn sm" onClick={clear}>{t.settings.clearSearch}</button>
          </div>
        ) : (
          <>
            <header className="sethead">
              <div style={{ maxWidth: 760, margin: "0 auto" }}>
                <div className="row">
                  <h2 style={{ fontSize: 18, fontWeight: 600, letterSpacing: "-.02em" }}>{t.settings.pages[page].title}</h2>
                  <span style={{ marginLeft: "auto" }} />
                  {!current.soon && <span className="meta">{t.settings.autosaved}</span>}
                </div>
                <p style={{ fontSize: 13, color: "var(--muted)", marginTop: 2 }}>{t.settings.pages[page].hint}</p>
              </div>
            </header>
            <div ref={body} className="setbody">
              <div style={{ maxWidth: 760, margin: "0 auto", display: "flex", flexDirection: "column", gap: 24 }}>
                <PageBody page={page} {...ctx} />
              </div>
            </div>
          </>
        )}
      </main>
    </div>
  );
}

type Ctx = { settings: Settings; save: Save; hit: string | null };

function PageBody({ page, settings, save, hit }: Ctx & { page: PageId }) {
  const t = useT();
  const s = t.settings;
  const ctx = { settings, save, hit };
  const savingSave = (change: Partial<Settings["saving"]>) => save({ saving: { ...settings.saving, ...change } });
  switch (page) {
    case "agents":
      return (
        <>
          <Card>
            <Item id="default-agent" hit={hit} title={s.defaultAgent} desc={s.defaultAgentDesc}>
              {KINDS.map(([kind, label]) => (
                <Option key={kind} on={settings.default_agent === kind} onClick={() => save({ default_agent: kind })}>
                  <AgentIcon kind={kind} />{label}
                </Option>
              ))}
            </Item>
          </Card>
          {(["claude", "codex"] as const).map((kind) => (
            <AgentCard key={kind} kind={kind} settings={settings} save={save} hit={hit} prefix="" />
          ))}
          <Group title={t.tools.title}>
            <Card>
              <div className="setitem" style={{ padding: 16 }}>
                <ToolsStatus />
              </div>
            </Card>
          </Group>
          <Soon title={s.moreAgents}>
            <SoonRow title="Antigravity" desc={s.nextAgents} tag="roadmap 9" />
            <SoonRow title={s.ownAgent} desc={s.ownAgentDesc} tag="roadmap 9" />
          </Soon>
        </>
      );
    case "accounts":
      return (
        <>
          <Card>
            <Item title="Claude Code" desc={s.cliLogin} stack={false}>
              <span className="meta">{s.today}</span>
            </Item>
            <Item title="Codex" desc={s.cliLogin} stack={false}>
              <span className="meta">{s.today}</span>
            </Item>
          </Card>
          <Soon title={s.coming}>
            <SoonRow title={s.severalAccounts} tag="roadmap 12" />
            <SoonRow title={s.accountPerTask} tag="roadmap 12" />
            <SoonRow title={s.nextAccount} tag="roadmap 12" />
          </Soon>
        </>
      );
    case "saving":
      return (
        <>
          <Card>
            <Item id="saving-default" hit={hit} title={s.saveByDefault} desc={s.saveByDefaultDesc}>
              <Toggle label={s.saveByDefault} on={settings.saving.enabled} onClick={() => savingSave({ enabled: !settings.saving.enabled })} />
            </Item>
            <Item id="saving-brief" hit={hit} title={s.shortAnswers}>
              <Toggle label={s.shortAnswers} on={settings.saving.brief} onClick={() => savingSave({ brief: !settings.saving.brief })} />
            </Item>
          </Card>
          <Card>
            <Item id="cheap-explore" hit={hit} title={s.cheapExplore} desc={s.cheapExploreDesc}>
              <Toggle label={s.cheapExplore} on={settings.cheap_explore} onClick={() => save({ cheap_explore: !settings.cheap_explore })} />
            </Item>
          </Card>
          {(["claude", "codex"] as const).map((kind) => (
            <AgentCard key={kind} kind={kind} settings={settings.saving} save={savingSave} hit={hit} prefix="saving-" note={s.whenSaving} />
          ))}
          <Group title={s.limits}>
            <Card>
              <Limit id="saving-messages" hit={hit} label={s.messagesPerChat} desc={s.messagesPerChatDesc} value={settings.saving.max_thread_messages} min={2} save={(n) => savingSave({ max_thread_messages: n })} />
              <Limit id="saving-agents" hit={hit} label={s.runningAgents} desc={s.runningAgentsDesc} value={settings.saving.max_live_agents} min={1} save={(n) => savingSave({ max_live_agents: n })} />
            </Card>
          </Group>
        </>
      );
    case "autofix":
      return (
        <Card>
          <Item id="autofix-default" hit={hit} title={s.onByDefault} desc={s.onByDefaultDesc}>
            <Toggle label={s.onByDefault} on={settings.auto_fix.enabled} onClick={() => save({ auto_fix: { ...settings.auto_fix, enabled: !settings.auto_fix.enabled } })} />
          </Item>
          <Limit id="autofix-minutes" hit={hit} label={s.minutesBetween} desc={s.minutesBetweenDesc} value={settings.auto_fix.minutes} min={1} save={(n) => save({ auto_fix: { ...settings.auto_fix, minutes: n } })} />
        </Card>
      );
    case "workers":
      return (
        <>
          <Card>
            <Limit id="workers-waiting" hit={hit} label={s.minutesWaiting} desc={s.minutesWaitingDesc} value={settings.workers.waiting_minutes} min={1} save={(n) => save({ workers: { ...settings.workers, waiting_minutes: n } })} />
            <Limit id="workers-quiet" hit={hit} label={s.minutesQuiet} desc={s.minutesQuietDesc} value={settings.workers.quiet_minutes} min={1} save={(n) => save({ workers: { ...settings.workers, quiet_minutes: n } })} />
          </Card>
          {(["claude", "codex"] as const).map((kind) => (
            <AgentCard key={kind} kind={kind} settings={settings.workers} save={(change) => save({ workers: { ...settings.workers, ...change } })} hit={hit} prefix="workers-" note={s.forWorkers} />
          ))}
        </>
      );
    case "worktrees":
      return (
        <>
          <Card>
            <Item id="worktrees-folder" hit={hit} title={s.folder} stack>
              <div className="pathbox mono" title={settings.worktrees_dir ?? undefined}>
                <span className="ell">{settings.worktrees_dir ?? `~/.orpheus/worktrees (${t.newTask.default})`}</span>
              </div>
              <button
                type="button"
                className="btn sm"
                style={{ height: 32 }}
                onClick={async () => {
                  const dir = await pickFolder({ directory: true });
                  if (dir) void save({ worktrees_dir: dir });
                }}
              >
                {s.choose}
              </button>
              {settings.worktrees_dir && (
                <button type="button" className="btn sm ghost" style={{ height: 32 }} onClick={() => save({ worktrees_dir: null })}>
                  {s.useDefault}
                </button>
              )}
            </Item>
          </Card>
          <Soon title={s.cleanup}>
            <SoonRow title={s.cleanupTitle} desc={s.cleanupDesc} tag="roadmap 11" />
          </Soon>
        </>
      );
    case "editor":
      return <EditorPage {...ctx} />;
    case "language":
      return (
        <Card>
          <Item id="language" hit={hit} title={s.language} desc={s.languageDesc} stack>
            {/* Each language is named in itself, so it can be found from the other one. */}
            {([["auto", s.languageAuto], ["en", "English"], ["pt-BR", "Português (Brasil)"]] as const).map(([value, label]) => (
              <Option key={value} on={(settings.language ?? "auto") === value} onClick={() => save({ language: value })}>{label}</Option>
            ))}
          </Item>
        </Card>
      );
    case "notifications":
      return (
        <Card>
          <Item id="notify-needs" hit={hit} title={s.notifyNeeds} desc={s.notifyNeedsDesc}>
            <Toggle label={s.notifyNeeds} on={settings.notifications.needs_you} onClick={() => save({ notifications: { ...settings.notifications, needs_you: !settings.notifications.needs_you } })} />
          </Item>
          <Item id="notify-done" hit={hit} title={s.notifyDone}>
            <Toggle label={s.notifyDone} on={settings.notifications.done} onClick={() => save({ notifications: { ...settings.notifications, done: !settings.notifications.done } })} />
          </Item>
        </Card>
      );
    case "shortcuts":
      return (
        <Card>
          {ACTIONS.map((a) => (
            <Shortcut key={a.id} action={a.id} label={t.shortcuts[a.id]} custom={settings.shortcuts} save={save} hit={hit} />
          ))}
        </Card>
      );
    case "prices":
      return <Prices {...ctx} custom={settings.prices} />;
  }
}

const mb = (bytes: number) => `${Math.round(bytes / 1_000_000)} MB`;

function EditorPage({ settings, save, hit }: Ctx) {
  const t = useT();
  const s = t.settings;
  const { fail } = useApp.getState();
  const [found, setFound] = useState<FoundEditor[]>([]);
  const [status, setStatus] = useState<EditorStatus | null>(null);
  const [progress, setProgress] = useState<EditorProgress | null>(null);
  const [busy, setBusy] = useState(false);
  const [command, setCommand] = useState(settings.editor.open_command ?? "");
  const [server, setServer] = useState(settings.editor.server_path ?? "");
  useEffect(() => setCommand(settings.editor.open_command ?? ""), [settings.editor.open_command]);
  useEffect(() => setServer(settings.editor.server_path ?? ""), [settings.editor.server_path]);

  const refresh = () => api.editorStatus().then(setStatus).catch((e) => fail(e));
  useEffect(() => {
    void api.detectEditors().then(setFound).catch((e) => fail(e));
    void refresh();
    const stop = api.onEditorProgress(setProgress);
    return () => void stop.then((off) => off());
  }, []);
  // The server path changes what is installed.
  useEffect(() => void refresh(), [settings.editor.server_path]);

  const editor = (change: Partial<Settings["editor"]>) => save({ editor: { ...settings.editor, ...change } });
  const commit = (key: "open_command" | "server_path", text: string) => {
    const value = text.trim() || null;
    if (value !== settings.editor[key]) void editor({ [key]: value });
  };
  const [removingServer, setRemovingServer] = useState(false);
  const run = (job: Promise<unknown>) => {
    setBusy(true);
    job.catch((e) => fail(e)).finally(() => (setBusy(false), setProgress(null), void refresh()));
  };
  const downloading = busy || status?.installing;
  const chosen = settings.editor.open_command ?? found[0]?.command;

  return (
    <>
      <Card>
        <Item id="editor-command" hit={hit} title={s.editorCommand} desc={s.editorCommandDesc} stack>
          <input
            aria-label={s.editorCommand}
            className="field mono"
            style={{ width: "100%" }}
            placeholder={found[0]?.command ?? "zed"}
            value={command}
            onChange={(e) => setCommand(e.target.value)}
            onBlur={() => commit("open_command", command)}
            onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          />
        </Item>
        <Item title={s.found} stack>
          {found.length === 0 && <span className="hint" style={{ color: "var(--muted)" }}>{s.nothingFound}</span>}
          <div style={{ display: "flex", flexDirection: "column", gap: 6, width: "100%" }}>
            {found.map((f) => (
              <div key={f.id} className="row" style={{ gap: 10 }}>
                <span style={{ fontWeight: 500, width: 110 }}>{f.label}</span>
                <span className="meta mono ell" style={{ flex: 1 }} title={f.command}>{f.command}</span>
                {chosen === f.command ? (
                  <span className="kbd">{t.newTask.default}</span>
                ) : (
                  <button type="button" className="btn sm" onClick={() => void editor({ open_command: f.command })}>{s.use}</button>
                )}
              </div>
            ))}
          </div>
        </Item>
      </Card>
      <Group title={s.vscodeInside}>
        <Card>
          <Item
            id="editor-server"
            hit={hit}
            title={status?.installed ? s.installed : s.notDownloaded}
            desc={status ? `code-server ${status.version}${status.custom ? s.fromPathBelow : status.supported ? s.aboutSize(mb(status.size)) : s.notAvailable}` : undefined}
          >
            {downloading ? (
              <span className="meta mono">{progress?.phase === "download" ? s.downloaded(mb(progress.done), mb(progress.total)) : progress?.phase === "verify" ? s.checking : progress?.phase === "extract" ? s.unpacking : s.starting}</span>
            ) : status?.installed && !status.custom ? (
              <>
                <button type="button" className="btn sm" onClick={() => run(api.editorInstall())}>{s.downloadAgain}</button>
                <button type="button" className="btn sm danger" onClick={() => setRemovingServer(true)}>{s.remove}</button>
              </>
            ) : !status?.installed && status?.supported ? (
              <button type="button" className="btn sm white" onClick={() => run(api.editorInstall())}>{s.download}</button>
            ) : null}
          </Item>
          <Item title={s.ownServer} desc={s.ownServerDesc} stack>
            <input
              aria-label={s.serverPath}
              className="field mono"
              style={{ width: "100%" }}
              placeholder="/usr/bin/code-server"
              value={server}
              onChange={(e) => setServer(e.target.value)}
              onBlur={() => commit("server_path", server)}
              onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
            />
          </Item>
        </Card>
        <span className="hint" style={{ fontSize: 12, color: "var(--muted)" }}>
          {s.serverNote}
        </span>
      </Group>
      {removingServer && (
        <ConfirmDialog
          title={s.removeServerTitle}
          hint={s.removeServerHint}
          action={s.remove}
          onClose={() => setRemovingServer(false)}
          onConfirm={() => (setRemovingServer(false), run(api.editorUninstall()))}
        />
      )}
    </>
  );
}

function Card({ children }: { children: ReactNode }) {
  return <div className="setcard">{children}</div>;
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 8, minWidth: 0 }}>
      <span style={{ fontWeight: 600, fontSize: 13 }}>{title}</span>
      {children}
    </div>
  );
}

/** One setting: title and description on the left, its controls on the right (or under, when `stack`). */
function Item({ id, hit, title, desc, stack, children }: { id?: string; hit?: string | null; title: string; desc?: string; stack?: boolean; children?: ReactNode }) {
  return (
    <div className="setitem">
      <div className={`setrow ${stack ? "stack" : ""}`} data-setting={id} data-hit={id && id === hit ? "" : undefined}>
        <div className="settext">
          <span style={{ fontWeight: 500 }}>{title}</span>
          {desc && <span className="hint" style={{ fontSize: 12, color: "var(--muted)" }}>{desc}</span>}
        </div>
        {children && <div className="row" style={{ flexWrap: "wrap", gap: 6 }}>{children}</div>}
      </div>
    </div>
  );
}

function Soon({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Group title={title}>
      <div className="setcard soon">{children}</div>
    </Group>
  );
}

function SoonRow({ title, desc, tag }: { title: string; desc?: string; tag: string }) {
  return (
    <div className="setitem">
      <div className="row" style={{ gap: 12, opacity: 0.9 }}>
        <div style={{ display: "flex", flexDirection: "column", minWidth: 0, flex: 1 }}>
          <span style={{ color: "var(--muted)", fontWeight: 500 }}>{title}</span>
          {desc && <span className="meta" style={{ whiteSpace: "normal" }}>{desc}</span>}
        </div>
        <span className="kbd">{tag}</span>
      </div>
    </div>
  );
}

function AgentCard({ kind, settings, save, hit, prefix, note }: { kind: "claude" | "codex"; settings: Pick<Settings, "claude" | "codex">; save: Save; hit: string | null; prefix: string; note?: string }) {
  const t = useT();
  const current = settings[kind];
  const name = kind === "claude" ? "Claude Code" : "Codex";
  const catalog = useCatalog(kind);
  const levels = effortsFor(catalog, kind, current.model ?? "");
  // A saved level stays in sight even if the model doesn't list it.
  const efforts = current.effort && !levels.includes(current.effort) ? [...levels, current.effort] : levels;
  const pick = (model: string) => {
    const accepted = effortsFor(catalog, kind, model);
    const effort = current.effort && accepted.includes(current.effort) ? current.effort : null;
    void save({ [kind]: { model: model || null, effort } });
  };
  return (
    <Card>
      <div className="setitem">
        <div className="row" style={{ gap: 10 }}>
          <AgentIcon kind={kind} />
          <span style={{ fontWeight: 600 }}>{name}</span>
          <span className="meta">{note ?? t.settings.builtIn}</span>
        </div>
      </div>
      <Item id={`${prefix}${kind}-model`} hit={hit} title={t.models.model}>
        <ModelChip label={t.settings.modelOf(name)} family={kind} value={current.model ?? ""} onPick={pick} icon wide />
      </Item>
      <Item id={`${prefix}${kind}-effort`} hit={hit} title={t.newTask.effort} stack>
        {["", ...efforts].map((v) => (
          <Option key={v} on={(current.effort ?? "") === v} onClick={() => save({ [kind]: { ...current, effort: v || null } })}>{v || t.newTask.default}</Option>
        ))}
      </Item>
    </Card>
  );
}

function Limit({ id, hit, label, desc, value, min, save }: { id: string; hit: string | null; label: string; desc?: string; value: number; min: number; save: (n: number) => Promise<unknown> }) {
  const [text, setText] = useState(String(value));
  useEffect(() => setText(String(value)), [value]);
  const commit = () => {
    const n = Math.floor(Number(text));
    if (n >= min && n !== value) void save(n);
    else setText(String(value));
  };
  return (
    <Item id={id} hit={hit} title={label} desc={desc}>
      <input aria-label={label} className="field mono" style={{ width: 92 }} type="number" min={min} value={text} onChange={(e) => setText(e.target.value)} onBlur={commit} onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()} />
    </Item>
  );
}

const PRICE_FIELDS: (keyof Price)[] = ["input", "output", "cache_read", "cache_write"];
const EMPTY = { model: "", input: "", output: "", cache_read: "", cache_write: "" };

function Prices({ custom, save, hit }: { custom: Settings["prices"]; save: Save; hit: string | null }) {
  const t = useT();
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
  const entries = Object.entries(custom);
  const [removingPrice, setRemovingPrice] = useState<string>();
  const removePrice = (model: string) => {
    const rest = { ...custom };
    delete rest[model];
    void save({ prices: rest }).then(() => setRemovingPrice(undefined));
  };

  return (
    <>
      {removingPrice && (
        <ConfirmDialog
          title={t.settings.removePriceTitle(removingPrice)}
          hint={t.settings.removePriceHint}
          action={t.settings.remove}
          onClose={() => setRemovingPrice(undefined)}
          onConfirm={() => removePrice(removingPrice)}
        />
      )}
      {entries.length > 0 && (
        <Group title={t.settings.yourPrices}>
          <Card>
            {entries.map(([model, price]) => (
              <Item key={model} title={model} stack>
                <span className="meta">{PRICE_FIELDS.map((f) => `${t.settings.priceFields[f].toLowerCase()} $${price[f]}`).join(" · ")}</span>
                <span style={{ flex: 1 }} />
                <button type="button" className="btn sm ghost" onClick={() => setRemovingPrice(model)}>
                  {t.settings.remove}
                </button>
              </Item>
            ))}
          </Card>
        </Group>
      )}
      <Group title={t.settings.setAPrice}>
        <Card>
          <div className="setitem" data-setting="prices-custom" data-hit={hit === "prices-custom" ? "" : undefined}>
            <form style={{ display: "flex", flexDirection: "column", gap: 10 }} onSubmit={add}>
              <div className="row" style={{ flexWrap: "wrap", gap: 8, alignItems: "flex-end" }}>
                <label className="pricefield" style={{ flex: "1 1 220px" }}>
                  <span className="hint">{t.models.model}</span>
                  <input className="field mono" list="price-models" placeholder={t.models.model.toLowerCase()} value={draft.model} onChange={(e) => choose(e.target.value)} />
                </label>
                <datalist id="price-models">
                  {Object.keys(builtIn).map((m) => <option key={m} value={m} />)}
                </datalist>
                {PRICE_FIELDS.map((field) => (
                  <label key={field} className="pricefield" style={{ width: 112 }}>
                    <span className="hint">{t.settings.priceFields[field]}</span>
                    <input className="field mono" type="number" min="0" step="any" value={draft[field]} onChange={(e) => setDraft({ ...draft, [field]: e.target.value })} />
                  </label>
                ))}
              </div>
              <div className="row">
                <span className="hint" style={{ flex: 1 }}>{t.settings.priceHint}</span>
                <button type="submit" className="btn sm">{t.settings.setPrice}</button>
              </div>
            </form>
          </div>
        </Card>
      </Group>
    </>
  );
}

function Shortcut({ action, label, custom, save, hit }: { action: Action; label: string; custom: Settings["shortcuts"]; save: Save; hit: string | null }) {
  const t = useT();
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
      if (!["Control", "Alt", "Shift", "Meta"].includes(e.key)) setProblem(t.settings.useModifier);
      return;
    }
    const taken = ACTIONS.find((a) => a.id !== action && combos[a.id] === combo);
    if (taken) return setProblem(t.settings.alreadyUsed(t.shortcuts[taken.id]));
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
    <Item id={`shortcut-${action}`} hit={hit} title={label} desc={problem || undefined}>
      {custom[action] && <button type="button" className="btn sm ghost" onClick={reset}>{t.settings.reset}</button>}
      <button
        type="button"
        className={`opt mono ${recording ? "on" : ""}`}
        data-recording={recording ? "" : undefined}
        onClick={() => setRecording(true)}
        onBlur={() => (setRecording(false), setProblem(""))}
        onKeyDown={record}
      >
        {recording ? t.settings.pressKeys : combos[action]}
      </button>
    </Item>
  );
}

function Option({ on, onClick, children }: { on: boolean; onClick: () => void; children: ReactNode }) {
  return <button type="button" className={`opt ${on ? "on" : ""}`} aria-pressed={on} onClick={onClick}>{children}</button>;
}

function Toggle({ on, onClick, label }: { on: boolean; onClick: () => void; label: string }) {
  const t = useT();
  return (
    <button type="button" className={`opt ${on ? "on" : ""}`} role="switch" aria-checked={on} aria-label={label} onClick={onClick}>
      <span className="sw" aria-hidden />{on ? t.settings.on : t.settings.off}
    </button>
  );
}
