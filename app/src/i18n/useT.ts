import { useApp } from "../store/app";
import { copies, resolveLang, systemLanguage } from ".";

/** The text in the chosen language; the component renders again when it changes. */
export const useT = () => copies[useApp((s) => resolveLang(s.settings.language, systemLanguage()))];
