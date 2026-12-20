# Contributing to Orpheus

<p>
  <b>English</b> · <a href="CONTRIBUTING.pt-BR.md">Português</a>
</p>

Thanks for helping out with Orpheus. This guide covers how to run Orpheus from source, run the tests, and send a pull request.

To report a bug or suggest a feature, [open an issue](https://github.com/nahtanpng/orpheus/issues/new).

## Project layout

| Folder | Contents |
|---|---|
| `crates/orpheus-core` | agents, terminals, hooks, worktrees, bots, messages and the daemon |
| `crates/orpheus-cli` | the `orpheus` CLI used by the agents |
| `app/` | Tauri window and React interface |
| `design/` | v2 identity tokens and sprites |
| `site/` | landing page (React, Tailwind CSS, Vite) |

## Development setup

You need what [building from source](README.md#installation) needs.

```sh
cd app
npm install
npm run tauri dev             # run in development mode
npm run tauri build           # build the packages of your system into target/release/bundle/
```

To keep a development build away from your own tasks and bots, give it a folder of its own:

```sh
ORPHEUS_HOME=~/.orpheus-dev npm run tauri dev
```

In PowerShell:

```powershell
$env:ORPHEUS_HOME = "$HOME\.orpheus-dev"; npm run tauri dev
```

Only one Orpheus window runs at a time, so quit the other one first.

## Tests

```sh
cd app && npm install && npm test && npm run build && cd ..
cargo test
cargo clippy --workspace --all-targets -- -D warnings
```

End-to-end smoke tests run against the real Claude Code and count towards your plan usage. The folder you pass must be trusted and outside any git repository:

```sh
cargo build -p orpheus-cli && cargo run --example smoke -- <folder>
cargo run --example smoke_question -- <folder>
```

## Design

The interface has a dark theme only, and amber means only "your turn". Read [design/README.md](design/README.md) before changing how things look.

## Pull requests

- Keep each pull request small and focused on one change.
- Title it in the [Conventional Commits](https://www.conventionalcommits.org) style, `type: summary`, for example `feat: …` or `fix: …`.
- Run the tests and Clippy above before you open the pull request. CI runs them again on Linux and macOS.
- If the change is visible to users, update `README.md` and `docs/guide.md`, and their Portuguese versions.
- New interface text goes in `app/src/i18n/en.ts` and `app/src/i18n/pt.ts` (the build fails if one is missing a key); text for the tray and notifications goes in `app/src-tauri/src/i18n.rs`.

## Releasing

Releases are built by [`.github/workflows/release.yml`](.github/workflows/release.yml) and installed apps update from them.

Once, create the key that signs updates, put the content of `orpheus.key.pub` in `plugins.updater.pubkey` in `app/src-tauri/tauri.conf.json`, and give the private key to GitHub. Keep a copy of it somewhere safe: without it, installed apps can't be updated anymore.

```sh
cd app
npm run tauri signer generate -- -w ~/.tauri/orpheus.key
gh secret set TAURI_SIGNING_PRIVATE_KEY < ~/.tauri/orpheus.key
gh secret set TAURI_SIGNING_PRIVATE_KEY_PASSWORD
```

For each release:

1. Set the version in the workspace `Cargo.toml` (and `app/package.json`), run `cargo check` so `Cargo.lock` follows, write the notes in `docs/release-notes/<version>.md` (what was done, and thanks to everyone who took part), and merge it into `main`. The workflow stops if that file is missing; its text becomes the release body and the `notes` the app shows when it offers the update.
2. Tag that commit and push the tag: `git tag v0.1.0 && git push origin v0.1.0`.
3. The workflow leaves a draft release. Check that it has the Linux and macOS files and `latest.json`, then publish it. Apps only see published releases.

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE), the same license as Orpheus.
