import { useLayoutEffect, useRef, useState } from "react";
import { type Agent, type Answer, api } from "../lib/ipc";
import { useApp } from "../store/app";

export function useAnswer(agent: Agent) {
  const toast = useApp((s) => s.toast);
  const fail = useApp((s) => s.fail);
  return (answer: Omit<Answer, "question_id">) => {
    if (!agent.question) return;
    api
      .answer(agent.id, { ...answer, question_id: agent.question.id })
      .then(() => !answer.release && toast({ text: `Answer sent to ${agent.bot ?? agent.kind}.` }))
      .catch((e) => fail(e, "The answer was not sent"));
  };
}

/** Question inside the card. Only offers to answer if the whole text fits. */
export function CardQuestion({ agent, onOpen }: { agent: Agent; onOpen: () => void }) {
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
            <button className="btn sm turn" onClick={() => answer({ allow: true })}>Allow</button>
            <button className="btn sm" onClick={() => answer({ allow: false })}>Deny</button>
          </>
        )}
        <button className="btn sm ghost" style={{ marginLeft: "auto" }} onClick={onOpen}>Open</button>
      </div>
    </div>
  );
}

/** Question on the agent screen: whole command and keys 1 to 9. */
export function AgentQuestion({ agent }: { agent: Agent }) {
  const q = agent.question!;
  const answer = useAnswer(agent);
  const options =
    q.kind === "choice"
      ? q.options.map((label, i) => ({ label, run: () => answer({ choice: i }) }))
      : [
          ...(q.complete ? [{ label: "Allow", run: () => answer({ allow: true }) }] : []),
          { label: "Deny", run: () => answer({ allow: false }) },
        ];

  const latest = useRef(options);
  latest.current = options;
  useLayoutEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      // While typing (terminal included) a digit is text, not an answer.
      if (/^(INPUT|TEXTAREA)$/.test(target.tagName) || e.ctrlKey || e.altKey || e.metaKey) return;
      if (useApp.getState().modal) return;
      latest.current[Number(e.key) - 1]?.run();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="askbox">
      <span className="row" style={{ color: "var(--turn)", fontWeight: 600, fontSize: 13 }}>
        <span className="dot turn" />
        {agent.bot ?? agent.kind} asks
      </span>
      <span style={{ fontSize: 15, lineHeight: 1.5 }}>{q.text}</span>
      {q.detail && <pre className="cmd">{q.detail}</pre>}
      {!q.complete && <span className="err">Command too large: check it and allow it in the terminal.</span>}
      <div className="row" style={{ gap: 8, flexWrap: "wrap" }}>
        {options.map((o, i) => (
          <button key={i} className={`btn ${i === 0 && q.kind === "permission" && q.complete ? "turn" : ""}`} onClick={o.run}>
            <span className="kbd">{i + 1}</span>
            {o.label}
          </button>
        ))}
        {/* Codex shows its own dialog only after the request is released. */}
        {agent.kind === "codex" && (
          <button className="btn ghost" style={{ marginLeft: "auto" }} onClick={() => answer({ release: true })}>
            Answer in terminal
          </button>
        )}
      </div>
    </div>
  );
}
