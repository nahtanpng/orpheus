import { Search } from "lucide-react";
import { useState } from "react";
import { Dialog } from "../components/ui";
import { useApp } from "../store/app";
import { bindings } from "../store/shortcuts";
import { baseName, columnOf, search } from "../store/board";

interface Item {
  group: string;
  label: string;
  hint: string;
  dot: string;
  run: () => void;
}

export function Palette() {
  const agents = useApp((s) => s.agents);
  const keys = bindings(useApp((s) => s.settings.shortcuts));
  const [query, setQuery] = useState("");
  const [index, setIndex] = useState(0);
  const projects = useApp((s) => s.projects);
  const { open, jumpOldest, openTerminal } = useApp.getState();
  const close = () => useApp.setState({ modal: null });

  const actions: Item[] = [
    { label: "New task", hint: keys.new_task, run: () => useApp.setState({ modal: "new" }) },
    { label: "Answer the oldest", hint: keys.jump, run: () => (close(), jumpOldest()) },
    { label: "Go to the board", hint: "", run: () => open({ name: "board" }) },
    { label: "Open bots", hint: "", run: () => open({ name: "bots" }) },
    ...projects.map((p) => ({
      label: `New terminal in ${baseName(p)}`,
      // Tells apart two folders with the same name.
      hint: projects.some((q) => q !== p && baseName(q) === baseName(p)) ? p : "",
      run: () => (close(), void openTerminal(p)),
    })),
  ]
    .filter((a) => a.label.toLowerCase().includes(query.trim().toLowerCase()))
    .map((a) => ({ ...a, group: "Actions", dot: "" }));
  const found: Item[] = search(Object.values(agents), query)
    .slice(0, 8)
    .map((a) => ({
      group: "Agents",
      label: a.title || "untitled",
      hint: `${a.bot ?? a.kind} · ${baseName(a.project)}`,
      dot: columnOf(a.state),
      run: () => open({ name: "agent", id: a.id }),
    }));
  const items = [...found, ...actions];
  const selected = Math.min(index, items.length - 1);

  return (
    <Dialog label="Search" width={600} top={120} onClose={close}>
      <div className="row" style={{ padding: "0 16px", height: 56, borderBottom: "1px solid var(--line)", gap: 12, flex: "none" }}>
        <Search size={18} color="var(--faint)" />
        <input
          aria-label="Search agents or actions"
          autoFocus
          style={{ flex: 1, minWidth: 0, height: 54, background: "transparent", border: 0, outline: "none", fontSize: 16 }}
          placeholder="Search agent, project or action…"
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
            <button className={`pitem ${i === selected ? "on" : ""}`} onClick={item.run}>
              <span className={`dot ${item.dot}`} />
              <span className="ell" style={{ flex: 1 }}>{item.label}</span>
              <span className="meta">{item.hint}</span>
            </button>
          </div>
        ))}
        {items.length === 0 && <span className="muted" style={{ padding: "16px 14px" }}>Nothing found for "{query}".</span>}
      </div>
    </Dialog>
  );
}
