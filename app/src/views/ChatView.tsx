import { open as pickFiles } from "@tauri-apps/plugin-dialog";
import { ArrowLeft, ChevronDown, ChevronRight, Paperclip, Square, X } from "lucide-react";
import { type KeyboardEvent, memo, type ReactNode, type RefObject, useEffect, useLayoutEffect, useRef, useState } from "react";
import { Markdown } from "../components/Markdown";
import { AgentQuestion } from "../components/QuestionActions";
import { Filo } from "../components/Sprite";
import { type Agent, api, type ChatSubagent } from "../lib/ipc";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useChat } from "../lib/useChat";
import { takePastedImages, useDroppedPaths } from "../lib/useFileDrop";
import { useApp } from "../store/app";
import { baseName, canResume, contextIsFull, limitNote } from "../store/board";
import { composed, duration, EMPTY_BOX, type Item, relative, settle, userCount, verb } from "../store/chat";

/** Lines drawn at once: a long conversation shows its end. */
const PAGE = 200;

let nextPending = 1;

export function ChatView({ agent, now, covered, drops, keys, field, footer, screen, onTerminal, onDiff }: {
  agent: Agent;
  now: number;
  /** The sidebar hides it: nothing is read. */
  covered: boolean;
  /** Takes dropped files. */
  drops: boolean;
  /** Answers a question by number. */
  keys: boolean;
  /** The composer's text area. */
  field: RefObject<HTMLTextAreaElement | null>;
  /** Shown above the composer. */
  footer: ReactNode;
  /** The last lines of the terminal. */
  screen: () => string;
  onTerminal: () => void;
  onDiff: () => void;
}) {
  const t = useT();
  const id = agent.id;
  const who = agent.bot ?? agent.kind;
  const editChat = useApp((s) => s.editChat);
  const fail = useApp((s) => s.fail);
  const usage = useApp((s) => s.usage);
  const { draft, files, pending } = useApp((s) => s.chats[id] ?? EMPTY_BOX);
  // Another session: what was sent to the old one will not show up.
  const chat = useChat(id, null, !covered, () => editChat(id, () => ({ pending: [] })));
  const [open, setOpen] = useState<{ sub: ChatSubagent; description: string } | null>(null);
  const [sending, setSending] = useState(false);

  const waiting = settle(pending, chat.items);
  useEffect(() => {
    if (waiting !== pending) editChat(id, (box) => ({ pending: settle(box.pending, chat.items) }));
  }, [waiting, pending, chat.items, editChat, id]);

  const exited = agent.state === "exited";
  const working = agent.state === "working";
  const question = exited ? null : agent.question;
  const blocked = !exited && !question && (agent.state === "needs_you" || !!agent.setup);
  const starting = agent.state === "starting";
  const limit = limitNote(agent, usage, now);
  const disabled = blocked || starting || (exited && !canResume(agent));

  const attach = (paths: string[]) => {
    editChat(id, (box) => ({ files: [...new Set([...box.files, ...paths])] }));
    field.current?.focus();
  };
  const composing = !open;
  const over = useDroppedPaths(attach, drops && composing);
  const choose = async () => {
    const picked = await pickFiles({ multiple: true });
    if (picked?.length) attach(picked);
  };

  const message = composed(draft, files);
  const send = () => {
    // Before the first reading there is nothing to tell the message apart by.
    if (!message || disabled || sending || !chat.loaded) return;
    setSending(true);
    const after = userCount(chat.items);
    // An answer to a question never shows as a message of its own.
    const answering = !!question;
    api
      .instruct(id, message)
      .then(() =>
        editChat(id, (box) => ({
          draft: box.draft === draft ? "" : box.draft,
          files: box.files.filter((f) => !files.includes(f)),
          pending: answering ? box.pending : [...box.pending, { id: nextPending++, text: message, after }],
        })),
      )
      .catch((e) => fail(e, texts().chat.notSent))
      .finally(() => setSending(false));
  };
  const stop = () => void api.pause(id).catch((e) => fail(e));
  const onKey = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Enter" && !e.shiftKey) send();
    else if (e.key === "Escape" && working) stop();
    else return;
    e.preventDefault();
  };

  useEffect(() => {
    if (!disabled && composing && !covered) field.current?.focus();
  }, [disabled, composing, covered, field]);

  const running = working ? [...chat.items].reverse().find((i) => i.type === "tool" && !i.result) : undefined;

  return (
    <div className="chat">
      {open ? (
        <Subagent key={open.sub.agent} agent={agent} sub={chat.subagents.find((s) => s.agent === open.sub.agent) ?? open.sub} description={open.description} covered={covered} onBack={() => setOpen(null)} />
      ) : (
        <Scroll follow={[chat.items, waiting.length, question?.id, blocked, limit, working]}>
          {chat.error ? (
            <div className="chat-note">
              <span className="err">{t.chat.readFailed}</span>
              <span className="meta">{chat.error}</span>
              <div className="row">
                <button className="btn sm" onClick={chat.retry}>{t.common.retry}</button>
                <button className="btn sm" onClick={onTerminal}>{t.chat.openTerminal}</button>
              </div>
            </div>
          ) : !chat.loaded ? (
            <p className="meta">{t.common.loading}</p>
          ) : (
            chat.items.length === 0 && !blocked && (
              <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: 8, padding: 32, textAlign: "center" }}>
                <Filo pose="idle" scale={2} />
                <span>{t.chat.empty}</span>
                <span className="meta">{t.chat.emptyHint(who)}</span>
              </div>
            )
          )}
          <Items items={chat.items} subagents={chat.subagents} cwd={agent.cwd} live={working || agent.state === "needs_you"} onDiff={onDiff} onOpen={(sub, description) => setOpen({ sub, description })} />
          {(working || starting) && (
            <div className="row" role="status">
              <span className="dot working" />
              <span style={{ fontSize: 13 }}>{starting ? t.chat.starting : t.columns.working.title}</span>
              {running?.type === "tool" && <span className="meta ell">{relative(running.summary, agent.cwd)}</span>}
            </div>
          )}
          {agent.state === "done" && (agent.added > 0 || agent.removed > 0) && (
            <div className="chat-note" style={{ flexDirection: "row", alignItems: "center" }}>
              <span className="mono" style={{ fontSize: 12 }}>
                <span style={{ color: "var(--done)" }}>+{agent.added}</span> <span style={{ color: "var(--del)" }}>−{agent.removed}</span>
              </span>
              <span className="meta">{t.chat.inThisTask}</span>
              <button className="btn sm" style={{ marginLeft: "auto" }} onClick={onDiff}>{t.chat.viewDiff}</button>
            </div>
          )}
          {question && <AgentQuestion key={question.id} agent={agent} keys={keys && composing} />}
          {limit && !exited && (
            <Turn title={limit}>
              <span>{t.chat.afterReset}</span>
              <div className="row">
                <button className="btn sm" onClick={onTerminal}>{t.chat.openTerminal}</button>
              </div>
            </Turn>
          )}
          {blocked && <Waiting who={who} setup={!!agent.setup} screen={screen} onTerminal={onTerminal} />}
        </Scroll>
      )}
      {footer}
      {composing && (
        <div className="chat-foot">
          {waiting.map((p) => (
            <div key={p.id} className="pending">
              <span className="meta">{working ? t.chat.queued : t.chat.sent}</span>
              <span className="ell" title={p.text}>{p.text}</span>
              <button className="btn sm ghost" style={{ marginLeft: "auto", padding: "0 6px" }} aria-label={t.common.dismiss} title={t.chat.stopWaiting} onClick={() => editChat(id, (box) => ({ pending: box.pending.filter((q) => q.id !== p.id) }))}>
                <X size={13} />
              </button>
            </div>
          ))}
          {contextIsFull(agent) && !exited && agent.kind === "claude" && (
            <div className="pending">
              <span className="ell">{t.chat.contextFull(agent.context_percent ?? 0)}</span>
              <button
                className="btn sm"
                style={{ marginLeft: "auto" }}
                disabled={working || sending || blocked}
                title={working ? t.chat.compactWhenIdle : t.chat.compactHint}
                onClick={() => void api.instruct(id, "/compact").catch((e) => fail(e, t.chat.notSent))}
              >
                {t.chat.compact}
              </button>
            </div>
          )}
          <div className={`chatbox ${over ? "dropping" : ""}`}>
            {files.length > 0 && (
              <div className="row" style={{ flexWrap: "wrap", gap: 6 }}>
                {files.map((f) => (
                  <button key={f} className="btn sm" title={`${f} · ${t.chat.remove}`} onClick={() => editChat(id, (box) => ({ files: box.files.filter((x) => x !== f) }))}>
                    {baseName(f)}
                    <X size={12} />
                  </button>
                ))}
              </div>
            )}
            <textarea
              ref={field}
              aria-label={t.chat.message}
              rows={2}
              value={draft}
              disabled={blocked || (exited && !canResume(agent))}
              placeholder={
                blocked ? t.chat.answerInTerminal
                : question?.kind === "permission" ? t.chat.denies(who)
                : question ? t.chat.asAnswer
                : exited ? (canResume(agent) ? t.chat.messageResumes(who) : t.chat.nothingToResume)
                : t.chat.messageTo(who)
              }
              onChange={(e) => editChat(id, () => ({ draft: e.target.value }))}
              onKeyDown={onKey}
              onPaste={(e) => void takePastedImages(e, attach)}
            />
            <div className="row">
              <button className="btn sm ghost" style={{ padding: "0 6px" }} aria-label={t.newTask.attach} title={t.newTask.attach} onClick={() => void choose().catch((e) => fail(e))}>
                <Paperclip size={15} />
              </button>
              <span className="meta ell">{over ? t.chat.dropToAttach : t.chat.composerHint}</span>
              <span style={{ marginLeft: "auto" }} />
              {working && (
                <button className="btn sm" onClick={stop}>
                  <Square size={12} />{t.agent.stop}<span className="kbd">Esc</span>
                </button>
              )}
              <button className="btn sm white" disabled={!message || disabled || sending || !chat.loaded} onClick={send}>
                {working ? t.chat.queue : t.chat.send}<span className="kbd">Enter</span>
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

/** Stays at the end while what follows changes, unless the user scrolled up. */
function Scroll({ follow, children }: { follow: unknown[]; children: ReactNode }) {
  const box = useRef<HTMLDivElement>(null);
  const atEnd = useRef(true);
  useLayoutEffect(() => {
    if (atEnd.current) box.current!.scrollTop = box.current!.scrollHeight;
  }, follow);
  return (
    <div
      ref={box}
      className="chat-scroll"
      onScroll={(e) => {
        const el = e.currentTarget;
        atEnd.current = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
      }}
    >
      <div className="chat-col">{children}</div>
    </div>
  );
}

type OpenSubagent = (sub: ChatSubagent, description: string) => void;

function Items({ items, subagents, cwd, live, onDiff, onOpen }: {
  items: Item[];
  subagents: ChatSubagent[];
  cwd: string;
  /** A call with no result is still running. */
  live: boolean;
  onDiff: () => void;
  onOpen: OpenSubagent;
}) {
  const t = useT();
  const [shown, setShown] = useState(PAGE);
  const from = Math.max(0, items.length - shown);
  // Calls in a row sit closer than the messages around them.
  const groups: Item[][] = [];
  for (const item of items.slice(from)) {
    const call = item.type === "tool" || item.type === "subagent";
    const last = groups[groups.length - 1];
    if (call && last && (last[0].type === "tool" || last[0].type === "subagent")) last.push(item);
    else groups.push([item]);
  }
  return (
    <>
      {from > 0 && (
        <button className="btn sm ghost" style={{ alignSelf: "center" }} onClick={() => setShown(shown + PAGE)}>
          {t.chat.earlier}
        </button>
      )}
      {groups.map((group) => {
        const [first] = group;
        if (first.type === "user") return <div key={first.id} className="said">{first.text}</div>;
        if (first.type === "agent") return <Markdown key={first.id} text={first.text} />;
        return (
          <div key={first.id} style={{ display: "flex", flexDirection: "column", gap: 2 }}>
            {group.map((item) => {
              if (item.type === "tool") return <Tool key={item.id} item={item} cwd={cwd} live={live} onDiff={onDiff} />;
              if (item.type !== "subagent") return null;
              const sub = subagents.find((s) => s.id === item.id);
              const done = sub?.finished || !!item.result;
              return (
                <button key={item.id} className="subrow" disabled={!sub} onClick={() => sub && onOpen(sub, item.description)}>
                  <span className={`dot ${done ? "done" : live ? "working" : "idle"}`} />
                  <span className="muted">{t.chat.subagent}</span>
                  <span className="ell">{item.description}</span>
                  {sub && <span className="meta" style={{ marginLeft: "auto", whiteSpace: "nowrap" }}>{t.chat.tools(sub.tools)} · {duration(sub.seconds)}</span>}
                  {sub && <ChevronRight size={14} />}
                </button>
              );
            })}
          </div>
        );
      })}
    </>
  );
}

const Tool = memo(
  function Tool({ item, cwd, live, onDiff }: { item: Extract<Item, { type: "tool" }>; cwd: string; live: boolean; onDiff: () => void }) {
    const t = useT();
    const [open, setOpen] = useState(false);
    const result = item.result;
    // Only files of the task show in its diff.
    const inTask = !!item.file && relative(item.file, cwd) !== item.file;
    const summary = relative(item.file ?? item.summary, cwd);
    return (
      <div>
        <div className="toolrow">
          <button aria-expanded={open} disabled={!result?.output} onClick={() => setOpen(!open)}>
            {open ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
            <span style={{ color: "var(--text)", fontWeight: 500, flex: "none" }}>{verb(item.name)}</span>
            <span className="mono ell" style={{ fontSize: 12 }}>{summary}</span>
            <span style={{ marginLeft: "auto" }} />
            {!result ? (
              live ? <span className="dot working" /> : <span className="meta">{t.chat.noResult}</span>
            ) : !result.ok ? (
              <span className="err">{result.note ?? t.chat.failed}</span>
            ) : item.file ? (
              <span className="mono" style={{ fontSize: 12, whiteSpace: "nowrap" }}>
                <span style={{ color: "var(--done)" }}>+{result.added}</span> <span style={{ color: "var(--del)" }}>−{result.removed}</span>
              </span>
            ) : (
              result.note && <span className="meta" style={{ whiteSpace: "nowrap" }}>{result.note}</span>
            )}
          </button>
          {inTask && result?.ok && (
            <button className="mdlink" style={{ flex: "none", fontSize: 12 }} onClick={onDiff}>{t.chat.viewDiff}</button>
          )}
        </div>
        {open && result && <pre className="cmd toolout">{result.output}</pre>}
      </div>
    );
  },
  // `onDiff` is made anew each render and always does the same.
  (a, b) => a.item === b.item && a.cwd === b.cwd && a.live === b.live,
);

function Subagent({ agent, sub, description, covered, onBack }: { agent: Agent; sub: ChatSubagent; description: string; covered: boolean; onBack: () => void }) {
  const t = useT();
  const chat = useChat(agent.id, sub.agent, !covered);
  return (
    <Scroll follow={[chat.items]}>
      <div className="row">
        <button className="btn sm ghost" onClick={onBack}>
          <ArrowLeft size={14} />{t.chat.backTo(agent.bot ?? agent.kind)}
        </button>
        <span className="meta" style={{ marginLeft: "auto" }}>{t.chat.tools(sub.tools)} · {duration(sub.seconds)}</span>
      </div>
      <strong style={{ fontWeight: 600 }}>{description}</strong>
      {chat.error && <span className="err">{chat.error}</span>}
      <Items items={chat.items} subagents={chat.subagents} cwd={agent.cwd} live={!sub.finished} onDiff={() => {}} onOpen={() => {}} />
    </Scroll>
  );
}

function Turn({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="askbox">
      <span className="row" style={{ color: "var(--turn)", fontWeight: 600, fontSize: 13 }}>
        <span className="dot turn" />
        {title}
      </span>
      {children}
    </div>
  );
}

/** What the chat can't show: a login, folder trust, a plan or a menu. */
function Waiting({ who, setup, screen, onTerminal }: { who: string; setup: boolean; screen: () => string; onTerminal: () => void }) {
  const t = useT();
  const [tail, setTail] = useState("");
  const read = useRef(screen);
  read.current = screen;
  useEffect(() => {
    const update = () => setTail(read.current());
    update();
    const timer = setInterval(update, 700);
    return () => clearInterval(timer);
  }, []);
  return (
    <Turn title={setup ? t.chat.setupInTerminal : t.chat.waitingInTerminal(who)}>
      <span>
        {setup
          ? t.chat.setupHint
          : t.chat.waitingHint}
      </span>
      {tail && <pre className="cmd">{tail}</pre>}
      <div className="row">
        <button className="btn sm white" onClick={onTerminal}>{t.chat.continueInTerminal}</button>
      </div>
    </Turn>
  );
}
