import { Search } from "lucide-react";
import { useState } from "react";
import { Dialog } from "../components/ui";
import { useT } from "../i18n/useT";
import { useApp } from "../store/app";
import { bindings } from "../store/shortcuts";
import { columnOf, search } from "../store/board";
import { useProjectName } from "../lib/useProjectName";

const MAX_AGENTS = 8;

interface Item {
  group: string;
  label: string;
  hint: string;
  dot: string;
  run: () => void;
}

export function Palette() {
  const t = useT();
  const pname = useProjectName();
  const agents = useApp((s) => s.agents);
  const keys = bindings(useApp((s) => s.settings.shortcuts));
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const projects = useApp((s) => s.projects);
  const { open, jumpOldest, openTerminal } = useApp.getState();
  const close = () => useApp.setState({ modal: null });

  const actions: Item[] = [
    { label: t.sidebar.newTask, hint: keys.new_task, run: () => useApp.setState({ modal: "new" }) },
    { label: t.board.answerOldest, hint: keys.jump, run: () => (close(), jumpOldest()) },
    { label: t.palette.goToBoard, hint: keys.board, run: () => open({ name: "board" }) },
    { label: t.palette.openOrchestration, hint: "", run: () => open({ name: "orchestration" }) },
    { label: t.palette.openBots, hint: "", run: () => open({ name: "bots" }) },
    { label: t.palette.openOffice, hint: "", run: () => open({ name: "office" }) },
    { label: t.palette.openArchive, hint: "", run: () => open({ name: "archive" }) },
    { label: t.palette.openAutomations, hint: keys.automations, run: () => open({ name: "automations" }) },
    { label: t.palette.openSpend, hint: "", run: () => open({ name: "spend" }) },
    { label: t.palette.openSettings, hint: "", run: () => open({ name: "settings" }) },
    ...projects.map((p) => ({
      label: t.menu.newTerminalIn(pname(p)),
      // Tells apart two projects with the same name.
      hint: projects.some((q) => q !== p && pname(q) === pname(p)) ? p : "",
      run: () => void openTerminal(p),
    })),
  ]
    .filter((a) => a.label.toLowerCase().includes(query.trim().toLowerCase()))
    .map((a) => ({ ...a, group: t.palette.actions, dot: "", run: () => (close(), a.run()) }));
  const matches = search(Object.values(agents), query);
  const total = matches.length;
  const found: Item[] = matches
    .slice(0, MAX_AGENTS)
    .map((a) => ({
      group: t.palette.agents,
      label: a.title || t.common.untitled,
      hint: `${a.bot ?? a.kind} · ${pname(a.project)}`,
      dot: columnOf(a.state),
      run: () => (close(), open({ name: "agent", id: a.id })),
    }));
  const more = Math.max(0, total - MAX_AGENTS);
  const items = [...found, ...actions];
  const selected = Math.min(index, items.length - 1);

  return (
    <Dialog label={t.sidebar.search} width={600} top={120} onClose={close}>
      <div className="row" style={{ padding: "0 16px", height: 56, borderBottom: "1px solid var(--line)", gap: 12, flex: "none" }}>
        <Search size={18} color="var(--faint)" />
        <input
          aria-label={t.palette.label}
          autoFocus
          style={{ flex: 1, minWidth: 0, height: 54, background: "transparent", border: 0, outline: "none", fontSize: 16 }}
          placeholder={t.palette.placeholder}
          value={query}
          onChange={(e) => (setQuery(e.target.value), setIndex(0))}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") setIndex(Math.min(selected + 1, items.length - 1));
            else if (e.key === "ArrowUp") setIndex(Math.max(selected - 1, 0));
            else if (e.key === "Enter") items[selected]?.run();
            else return;
            e.preventDefault();
          }}
        />
        <span className="kbd">Esc</span>
      </div>
      <div style={{ padding: 8, display: "flex", flexDirection: "column", gap: 2, maxHeight: 420, overflow: "auto" }}>
        {items.map((item, i) => (
          <div key={`${item.group}${i}`}>
            {items[i - 1]?.group !== item.group && <div className="grp" style={{ padding: "8px 14px 4px" }}>{item.group}</div>}
            <button ref={i === selected ? (el) => el?.scrollIntoView({ block: "nearest" }) : undefined} className={`pitem ${i === selected ? "on" : ""}`} onClick={item.run} onMouseMove={() => i !== selected && setIndex(i)}>
              <span className={`dot ${item.dot}`} />
              <span className="ell u-fill">{item.label}</span>
              <span className="meta">{item.hint}</span>
            </button>
          </div>
        ))}
        {more > 0 && <span className="meta" style={{ padding: "4px 14px" }}>{t.palette.more(more)}</span>}
        {items.length === 0 && <span className="muted" style={{ padding: "16px 14px" }}>{t.palette.nothing(query)}</span>}
      </div>
    </Dialog>
  );
}
