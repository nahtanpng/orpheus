import { type MenuItem } from "../lib/menu";
import { api, type Agent } from "../lib/ipc";
import { t as texts } from "../i18n";
import { useApp } from "../store/app";
import { canResume, projectName } from "../store/board";

const ask = (title: string, action: string, run: () => void, hint?: string) => useApp.setState({ ask: { title, hint, action, run } });

/** What can be done with a task from a card or from the sidebar. */
export function agentMenu(agent: Agent): MenuItem[] {
  const t = texts();
  const { open, resume, fail, toast } = useApp.getState();
  const exited = agent.state === "exited";
  const archive = (removeWorktree: boolean, force = false) =>
    api
      .archive(agent.id, removeWorktree, force)
      .then(() => {
        void api.editorStop(agent.id).catch(() => {});
        toast({
          text: removeWorktree ? t.agent.archivedAndRemoved : t.agent.archivedToast,
          undo: removeWorktree ? undefined : () => void api.unarchive(agent.id).catch((e) => fail(e)),
        });
      })
      .catch((e) => fail(e, t.agent.archiveFailed));
  return [
    { label: t.menu.open, run: () => open({ name: "agent", id: agent.id }) },
    ...(agent.worktree ? [{ label: t.card.reviewDiff, run: () => open({ name: "agent", id: agent.id, tab: "diff" as const }) }] : []),
    ...(canResume(agent) ? [{ label: t.common.resume, run: () => void resume(agent.id) }] : []),
    { separator: true },
    ...(exited ? [] : [{ label: t.agent.end, run: () => ask(t.agent.endTitle, t.agent.end, () => api.kill(agent.id).catch((e) => fail(e)), t.agent.endHint) }]),
    exited
      ? { label: t.agent.archive, run: () => void archive(false) }
      : { label: t.agent.archive, run: () => ask(t.menu.archiveRunningTitle, t.agent.archive, () => void archive(false), t.menu.archiveRunningHint) },
    ...(agent.worktree
      ? [{ label: t.agent.archiveAndRemove, danger: true, run: () => ask(t.agent.discardTitle, t.agent.discardAndRemove, () => void archive(true), t.agent.cantUndo) }]
      : []),
  ];
}

/** What can be done with a project from the sidebar. */
export function projectMenu(project: string): MenuItem[] {
  const t = texts();
  const { open, fail, toast } = useApp.getState();
  const name = projectName(project, useApp.getState().settings.project_names);
  return [
    {
      label: t.menu.newTaskIn(name),
      run: () => {
        useApp.setState({ filter: project, modal: "new" });
      },
    },
    { label: t.menu.rename, run: () => useApp.setState({ renaming: project }) },
    { label: t.menu.showOnBoard, run: () => (open({ name: "board" }), useApp.setState({ filter: project })) },
    { separator: true },
    {
      label: t.menu.removeProject,
      danger: true,
      run: () =>
        ask(t.menu.removeProjectTitle(name), t.menu.removeProject, () => {
          api
            .removeProject(project)
            .then(async () => {
              useApp.setState({ projects: await api.projects(), filter: useApp.getState().filter === project ? null : useApp.getState().filter });
              toast({ text: t.menu.projectRemoved(name) });
            })
            .catch((e) => fail(e, t.menu.projectNotRemoved));
        }, t.menu.removeProjectHint),
    },
  ];
}
