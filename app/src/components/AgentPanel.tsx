import { Maximize2, Minimize2 } from "lucide-react";
import { type PointerEvent, type RefObject, useRef, useState } from "react";
import type { Agent } from "../lib/ipc";
import { api } from "../lib/ipc";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { columnOf } from "../store/board";
import { DEFAULT_PREFS, loadPrefs, type PanelTab, resized, savePrefs, widthKey } from "../store/panel";
import { DiffView } from "./DiffView";
import { InfoView } from "./InfoView";
import { PrView } from "./PrView";

export const Changes = ({ agent }: { agent: Agent }) =>
  agent.added > 0 || agent.removed > 0 ? (
    <span className="mono" style={{ fontSize: 12, whiteSpace: "nowrap" }}>
      <span style={{ color: "var(--done)" }}>+{agent.added}</span> <span style={{ color: "var(--del)" }}>−{agent.removed}</span>
    </span>
  ) : null;

export function AgentPanel({ agent, box, tabs, tab, onTab, floating, expanded, onExpand, prUrl, onRequestChanges, onPropose, onMerge }: {
  agent: Agent;
  box: RefObject<HTMLElement | null>;
  tabs: PanelTab[];
  tab: PanelTab;
  onTab: (tab: PanelTab) => void;
  /** Over the terminal instead of beside it. */
  floating: boolean;
  /** The diff takes the whole view. */
  expanded: boolean;
  onExpand: (expanded: boolean) => void;
  prUrl: string | null;
  onRequestChanges: () => void;
  onPropose: () => void;
  onMerge: () => void;
}) {
  const t = useT();
  const fail = useApp((s) => s.fail);
  const [widths, setWidths] = useState(loadPrefs);
  const drag = useRef<{ x: number; width: number; room: number; moved: boolean } | null>(null);
  const key = widthKey(tab);
  const changed = !!(agent.added || agent.removed);
  const column = columnOf(agent.state);

  const resize = (width: number) => setWidths((w) => ({ ...w, [key]: width }));
  const start = (e: PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0 || !box.current) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    drag.current = { x: e.clientX, width: box.current.offsetWidth, room: box.current.parentElement!.clientWidth, moved: false };
  };
  const move = (e: PointerEvent) => {
    const d = drag.current;
    if (!d || (!d.moved && e.clientX === d.x)) return;
    d.moved = true;
    resize(resized(d.width, d.x, e.clientX, d.room));
  };
  const end = () => {
    // A click alone must not replace the width with what a small window allows.
    const moved = drag.current?.moved;
    drag.current = null;
    if (moved) savePrefs({ [key]: box.current?.offsetWidth });
  };
  const reset = () => {
    const width = DEFAULT_PREFS[key];
    resize(width);
    savePrefs({ [key]: width });
  };

  return (
    <>
      {!floating && !expanded && (
        <div
          className="divider"
          role="separator"
          aria-orientation="vertical"
          aria-label={t.panel.resize}
          title={t.panel.resizeHint}
          onPointerDown={start}
          onPointerMove={move}
          onLostPointerCapture={end}
          onDoubleClick={reset}
        />
      )}
      {/* Keeps the terminal's size behind the expanded diff, so the agent does not redraw. */}
      {!floating && expanded && <div className="agent-panel" aria-hidden style={{ width: widths[key], visibility: "hidden" }} />}
      <aside
        ref={box}
        tabIndex={-1}
        aria-label={t.panel.details}
        // Esc closes or restores it, instead of leaving the agent.
        data-esc={floating || expanded ? "" : undefined}
        className={`agent-panel ${expanded ? "expanded" : floating ? "floating" : ""}`}
        style={expanded ? undefined : { width: widths[key] }}
      >
        <div className="row" style={{ gap: 4, height: 44, flex: "none", padding: "0 12px", borderBottom: "1px solid var(--line)" }}>
          {tabs.map((id) => (
            <button key={id} className={`tab ${id === tab ? "on" : ""}`} aria-pressed={id === tab} onClick={() => onTab(id)}>
              {t.panel.tabs[id]}
              {id === "diff" && <Changes agent={agent} />}
            </button>
          ))}
          <span style={{ marginLeft: "auto" }} />
          {tab === "diff" && (expanded || changed) && (
            <button className="btn sm ghost" onClick={() => onExpand(!expanded)}>
              {expanded ? <><Minimize2 size={14} />{t.panel.restore}<span className="kbd">Esc</span></> : <><Maximize2 size={14} />{t.panel.expand}</>}
            </button>
          )}
        </div>
        {tab === "diff" && (column === "done" || column === "idle") && agent.worktree && changed && (
          <div className="banner" style={{ background: "var(--done-soft)", flexWrap: "wrap", rowGap: 8, gap: 8, padding: "10px 12px" }}>
            <span className="dot done" />
            <strong style={{ fontWeight: 600, fontSize: 13 }}>{t.panel.ready}</strong>
            <span style={{ marginLeft: "auto" }} />
            {agent.state !== "exited" && <button className="btn sm" onClick={onRequestChanges}>{t.panel.requestChanges}</button>}
            {prUrl ? (
              <button className="btn sm" onClick={() => api.openUrl(prUrl).catch((e) => fail(e))}>{t.panel.viewPr}</button>
            ) : (
              <button className="btn sm" onClick={onPropose}>{t.panel.openPr}</button>
            )}
            <button className="btn sm white" onClick={onMerge}>{t.panel.approveMerge}</button>
          </div>
        )}
        {tab === "diff" ? (
          <DiffView id={agent.id} />
        ) : tab === "pr" ? (
          // Loads again once a pull request has just been opened.
          <PrView key={prUrl} agent={agent} onOpen={onPropose} />
        ) : (
          <InfoView agent={agent} />
        )}
      </aside>
    </>
  );
}
