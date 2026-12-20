import { type FormEvent, useLayoutEffect, useRef, useState } from "react";
import { type Agent, type Answer, api } from "../lib/ipc";
import { t as texts } from "../i18n";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";

export function useAnswer(agent: Agent) {
  const toast = useApp((s) => s.toast);
  const fail = useApp((s) => s.fail);
  // The question being answered: a second key or click before the first one lands would answer twice.
  const sending = useRef<string>(undefined);
  return (answer: Omit<Answer, "question_id">) => {
    const id = agent.question?.id;
    if (!id || sending.current === id) return;
    sending.current = id;
    api
      .answer(agent.id, { ...answer, question_id: id })
      .then(() => !answer.release && toast({ text: texts().question.sent(agent.bot ?? agent.kind) }))
      .catch((e) => {
        sending.current = undefined;
        fail(e, texts().question.notSent);
      });
  };
}

/** Question inside the card. Only offers to answer if the whole text fits. */
export function CardQuestion({ agent, onOpen }: { agent: Agent; onOpen: () => void }) {
  const t = useT();
  const q = agent.question!;
  const answer = useAnswer(agent);
  const body = useRef<HTMLPreElement>(null);
  const [fits, setFits] = useState(false);

  useLayoutEffect(() => {
    const el = body.current!;
    const measure = () => {
      el.classList.remove("cut");
      const ok = q.complete && el.scrollHeight <= 74;
      el.classList.toggle("cut", !ok);
      setFits(ok);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [q.id, q.complete]);

  return (
    <div className="q">
      <span>{q.text}</span>
      <pre ref={body} className="cmd" hidden={!q.detail}>{q.detail}</pre>
      {q.kind === "choice" && fits && (
        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          {q.options.map((option, i) => (
            <button key={i} className="btn choice" onClick={() => answer({ choice: i })}>
              {option}
            </button>
          ))}
        </div>
      )}
      <div className="row" style={{ flexWrap: "wrap", gap: 6 }}>
        {q.kind === "permission" && fits && (
          <>
            <button className="btn sm turn" onClick={() => answer({ allow: true })}>{t.question.allow}</button>
            <button className="btn sm" onClick={() => answer({ allow: false })}>{t.question.deny}</button>
          </>
        )}
        <button className="btn sm ghost" style={{ marginLeft: "auto" }} onClick={onOpen}>{t.common.open}</button>
      </div>
    </div>
  );
}

/** Question on the agent screen: whole command and keys 1 to 9. */
export function AgentQuestion({ agent, keys }: { agent: Agent; keys: boolean }) {
  const t = useT();
  const q = agent.question!;
  const answer = useAnswer(agent);
  const options =
    q.kind === "choice"
      ? q.options.map((label, i) => ({ label, run: () => answer({ choice: i }) }))
      : [
          ...(q.complete ? [{ label: t.question.allow, run: () => answer({ allow: true }) }] : []),
          { label: t.question.deny, run: () => answer({ allow: false }) },
        ];

  /** The free text being written; null while the field is closed. */
  const [note, setNote] = useState<string | null>(null);
  const permission = q.kind === "permission";
  const sendNote = (e: FormEvent) => {
    e.preventDefault();
    const message = note?.trim();
    if (message) answer(permission ? { allow: false, message } : { message });
  };

  // No answering by number what is behind the panel.
  const latest = useRef(keys ? options : []);
  latest.current = keys ? options : [];
  useLayoutEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      // While typing (terminal included) a digit is text, not an answer.
      if (/^(INPUT|TEXTAREA|SELECT)$/.test(target.tagName) || target.isContentEditable || e.ctrlKey || e.altKey || e.metaKey) return;
      // A dialog, whichever opened it, has its own keys.
      if (useApp.getState().modal || document.querySelector(".scrim")) return;
      latest.current[Number(e.key) - 1]?.run();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="askbox">
      <span className="row" style={{ color: "var(--turn)", fontWeight: 600, fontSize: 13 }}>
        <span className="dot turn" />
        {t.question.asks(agent.bot ?? agent.kind)}
      </span>
      <span style={{ fontSize: 15, lineHeight: 1.5 }}>{q.text}</span>
      {q.detail && <pre className="cmd">{q.detail}</pre>}
      {!q.complete && <span className="err">{t.question.tooLarge}</span>}
      <div className="row" style={{ gap: 8, flexWrap: "wrap" }}>
        {options.map((o, i) => (
          <button key={i} className={`btn ${i === 0 && q.kind === "permission" && q.complete ? "turn" : ""}`} onClick={o.run}>
            <span className="kbd">{i + 1}</span>
            {o.label}
          </button>
        ))}
        <span style={{ marginLeft: "auto" }} />
        {note === null && (
          <button className="btn ghost" onClick={() => setNote("")}>
            {permission ? t.question.denyWithNote : t.question.answerWithNote}
          </button>
        )}
        {/* Codex shows its own dialog only after the request is released. */}
        {agent.kind === "codex" && (
          <button className="btn ghost" onClick={() => answer({ release: true })}>
            {t.question.answerInTerminal}
          </button>
        )}
      </div>
      {note !== null && (
        <form className="row" onSubmit={sendNote}>
          <input
            className="field"
            style={{ flex: 1 }}
            autoFocus
            aria-label={permission ? t.question.whyDenied : t.question.yourAnswer}
            placeholder={permission ? t.question.instead : t.question.yourAnswer}
            value={note}
            onChange={(e) => setNote(e.target.value)}
            onKeyDown={(e) => e.key === "Escape" && (e.preventDefault(), setNote(null))}
          />
          <button className="btn" style={{ height: 36 }} disabled={!note.trim()}>
            {permission ? t.question.denyAndSend : t.question.answerAndSend}
          </button>
        </form>
      )}
    </div>
  );
}
