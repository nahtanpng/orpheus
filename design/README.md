# Orpheus design (v2)

- Dark theme only. Colors live in `tokens.css`. The amber `--turn` is never decorative: it only means "your turn". The primary action is a white button.
- States: amber with border (your turn), pulsing white dot (working), green dot (done), ring (idle). Only one animated element, except in the Office, where the bots animate.
- Fonts: `@fontsource-variable/instrument-sans` (interface) and `@fontsource/jetbrains-mono` (anything coming from the terminal).
- Action icons: `lucide-react`. Pixel art only for the brand, avatars, mascot, empty states and the Office, at integer multiples.
- `sprites/logo*.svg` 15×16 lyre (resting and lit); `sprites/filo*.svg` 23×21 mascot; `sprites/avatars/` 16×16 gallery of Greek gods (`agent.svg` is for agents without a bot); `sprites/icon-*.svg` app and tray icons.
- The Office is an isometric Greek hall with no sprite files: `app/src/office/art/` draws its walls, furniture and the tunics under the bots' avatars at runtime. The floor plan is a square grid; only drawing goes through the projection in `app/src/office/iso.ts`.
- `hero/generate.py` draws the animated hero of the landing page (`site/`).
