// Writes one static page per language over the built index.html: search engines
// and link previews get the text without running the script.
import { mkdir, readFile, rm, writeFile } from "node:fs/promises";
import { pages } from "./dist-ssr/prerender.js";

const template = await readFile("dist/index.html", "utf8");
for (const { path, tag, head, body } of pages) {
  const html = template
    .replace('lang="en"', `lang="${tag}"`)
    .replace("<!--head-->", () => head)
    .replace('<div id="root"></div>', () => `<div id="root">${body}</div>`);
  await mkdir(`dist${path}`, { recursive: true });
  await writeFile(`dist${path}index.html`, html);
}
await rm("dist-ssr", { recursive: true });
