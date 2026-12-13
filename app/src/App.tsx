import { useEffect } from "react";
import { Sidebar } from "./components/Sidebar";
import { Toasts } from "./components/ui";
import { api } from "./lib/ipc";
import { useApp } from "./store/app";
import { AgentView } from "./views/AgentView";
import { ArchiveView } from "./views/Archive";
import { Board } from "./views/Board";
import { Bots } from "./views/Bots";
import { NewTask } from "./views/NewTask";
import { Palette } from "./views/Palette";
import { Welcome } from "./views/Welcome";

export default function App() {
  const view = useApp((s) => s.view);
  const modal = useApp((s) => s.modal);
  const fresh = useApp((s) => s.loaded && s.projects.length === 0 && Object.keys(s.agents).length === 0);

  useEffect(() => {
    const { apply, refresh, fail, open } = useApp.getState();
    // Listen before loading, so no event gets lost in between.
    const listening = Promise.all([
      api.onEvent(apply),
      api.onReset(() => void refresh().catch(fail)),
      api.onTrayOpen((id) => open({ name: "agent", id })),
    ]);
    void listening.then(refresh).catch((e) => fail(e, "Orpheus did not load"));
    void api.daemonOutdated().then((outdated) => {
      if (outdated) {
        useApp.getState().toast({
          text: "Orpheus was updated, but agents are still running on the previous version.",
          detail: "Use “Quit and stop agents” in the tray when they finish, then open Orpheus again.",
          error: true,
        });
      }
    });
    return () => void listening.then((stops) => stops.forEach((stop) => stop()));
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const { open, jumpOldest, view, modal } = useApp.getState();
      const key = e.key.toLowerCase();
      if (e.ctrlKey && !e.shiftKey && key === "k") useApp.setState({ modal: "palette" });
      else if (e.ctrlKey && !e.shiftKey && key === "n") useApp.setState({ modal: "new" });
      else if (e.altKey && key === "n") jumpOldest();
      else if (e.altKey && key === "b") open({ name: "board" });
      else if (e.key === "Escape" && !modal && view.name === "agent") {
        // In the terminal and in fields, Esc is theirs.
        if (/^(INPUT|TEXTAREA)$/.test((e.target as HTMLElement).tagName)) return;
        if (document.querySelector(".scrim")) return;
        open({ name: "board" });
      } else return;
      e.preventDefault();
      e.stopPropagation();
    };
    // Capture phase, so the shortcut works even with the terminal focused.
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  return (
    <div className="page">
      {fresh && view.name === "board" ? (
        <Welcome />
      ) : (
        <>
          <Sidebar />
          {view.name === "board" && <Board />}
          {view.name === "agent" && <AgentView key={view.id} id={view.id} initialTab={view.tab} />}
          {view.name === "bots" && <Bots initial={view.bot} />}
          {view.name === "archive" && <ArchiveView />}
        </>
      )}
      {modal === "new" && <NewTask />}
      {modal === "palette" && <Palette />}
      <Toasts />
    </div>
  );
}
