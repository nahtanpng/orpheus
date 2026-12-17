// The interface's text. No React and no store here, so the stores can use it.
import type { Settings } from "../lib/ipc";
import { type Copy, en } from "./en";
import { pt } from "./pt";

export type Lang = "en" | "pt";
export type { Copy };

export const copies: Record<Lang, Copy> = { en, pt };
const tags: Record<Lang, string> = { en: "en-US", pt: "pt-BR" };

/** The language to show for a saved choice; `system` is the browser's language tag. */
export function resolveLang(setting: Settings["language"] | undefined, system: string): Lang {
  if (setting === "en") return "en";
  if (setting === "pt-BR") return "pt";
  return system.toLowerCase().startsWith("pt") ? "pt" : "en";
}

// Outside a window (the tests) there is no system language to follow.
export const systemLanguage = () => (typeof window === "undefined" ? "en" : navigator.language);

let current: Lang = resolveLang("auto", systemLanguage());

export function setLanguage(setting: Settings["language"] | undefined) {
  current = resolveLang(setting, systemLanguage());
}

/** The text in the current language, for code outside a component. */
export const t = () => copies[current];
/** For `Intl` and the `toLocale*` methods. */
export const locale = () => tags[current];
