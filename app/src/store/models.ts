// What the model and effort pickers show, without React so it can be tested.
import type { Catalog, Model } from "../lib/ipc";
import { t } from "../i18n";
import { EFFORTS } from "./board";

export type Family = "claude" | "codex";

/** The listed model a saved value stands for. An alias like `fable` may be listed under a full id. */
export function findModel(catalog: Catalog | undefined, value: string): Model | undefined {
  const models = catalog?.models ?? [];
  return (
    models.find((m) => m.value === value) ??
    models.find((m) => !m.folded && m.name.toLowerCase().split(" ")[0] === value.toLowerCase())
  );
}

export const modelName = (catalog: Catalog | undefined, value: string) => findModel(catalog, value)?.name ?? value;

/** The effort levels to offer for a model, `""` meaning the CLI's own default. */
export function effortsFor(catalog: Catalog | undefined, family: Family, model: string): string[] {
  if (model) return findModel(catalog, model)?.efforts ?? EFFORTS[family];
  return catalog?.default_efforts.length ? catalog.default_efforts : EFFORTS[family];
}

export interface ModelRow {
  value: string;
  name: string;
  hint: string;
  custom?: boolean;
}

export interface ModelRows {
  top: ModelRow[];
  /** Older models, behind a toggle unless the search found them. */
  folded: ModelRow[];
  /** A search that matches nothing can be used as a model name. */
  custom: string | null;
}

export function modelRows(catalog: Catalog | undefined, query: string, current: string, defaultHint: string): ModelRows {
  const q = query.trim().toLowerCase();
  const matches = (row: ModelRow) => `${row.name} ${row.value} ${row.hint}`.toLowerCase().includes(q);
  const row = ({ value, name, hint }: Model): ModelRow => ({ value, name, hint });
  const models = catalog?.models ?? [];
  // A missing CLI can't run anything, its default included.
  const fallback: ModelRow[] = catalog?.source === "missing" ? [] : [{ value: "", name: t().models.default, hint: defaultHint }];
  const unlisted: ModelRow[] = current && catalog && !findModel(catalog, current) ? [{ value: current, name: current, hint: t().models.custom, custom: true }] : [];
  const top = [...fallback, ...unlisted, ...models.filter((m) => !m.folded).map(row)].filter(matches);
  const folded = models.filter((m) => m.folded).map(row).filter(matches);
  const nothing = q !== "" && !!catalog && !top.length && !folded.length;
  return { top, folded, custom: nothing ? query.trim() : null };
}
