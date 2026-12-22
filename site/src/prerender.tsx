import { renderToString } from "react-dom/server";
import { App } from "./App";
import { type Lang, paths, tags } from "./i18n";
import { head } from "./seo";

export const pages = (Object.keys(paths) as Lang[]).map((lang) => ({ path: paths[lang], tag: tags[lang], head: head(lang), body: renderToString(<App initial={lang} />) }));
