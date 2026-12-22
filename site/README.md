# Orpheus landing page

React, Tailwind CSS and Vite. It is separate from the app: it has its own dependencies.

```sh
cd site
npm install
npm run dev       # development server
npm run build     # static files in site/dist/
```

- The build prerenders one page per language (`/` and `/pt/`). The `<head>` tags are in `src/seo.ts`; `public/` has `robots.txt`, `sitemap.xml` and the link preview image `og.png`.
- The text, in English and Portuguese, is in `src/i18n.ts`.
- Colors follow [`design/README.md`](../design/README.md): amber only means "your turn".
- The hero art in `src/assets/hero/` is generated. Change [`design/hero/generate.py`](../design/hero/generate.py) and run `python3 design/hero/generate.py` from the repository root instead of editing the SVGs.
- Sprites come from `design/sprites/` (the animals of the demos are in `src/assets/avatars/`) and the screenshot from `docs/images/`.
