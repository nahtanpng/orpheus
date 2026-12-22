import { useApp } from "../store/app";
import { projectName } from "../store/board";

/** A function that gives a project's name, and renders again when a project is renamed. */
export function useProjectName() {
  const names = useApp((s) => s.settings.project_names);
  return (path: string) => projectName(path, names);
}
