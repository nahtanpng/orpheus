# Orpheus

A development environment for AI coding agents. Each task runs an agent (Claude Code,
Codex or a plain terminal) in its own git worktree, a kanban board shows which ones are
waiting for you, and the bots you create can talk to each other. Agents keep running
when you close the window.

> Early stage, Linux only.

## Requirements

- Linux with the [Tauri system dependencies](https://tauri.app/start/prerequisites/)
- A recent stable Rust toolchain (edition 2024) and Node.js
- `git`, plus [Claude Code](https://docs.claude.com/en/docs/claude-code) and/or [Codex](https://github.com/openai/codex) on your `PATH`
- Optional: [`gh`](https://cli.github.com/) to open and merge pull requests, `libayatana-appindicator` for the tray icon

## Running

```sh
cd app
npm install
npm run tauri dev
```

## Layout

| Folder | Contents |
|---|---|
| `crates/orpheus-core` | agents, terminals, hooks, worktrees, bots, messages and the daemon |
| `crates/orpheus-cli` | the `orpheus` CLI used by the agents |
| `app/` | Tauri window and React interface |
| `design/` | v2 identity tokens and sprites |

## How it works

- Agents run in a background daemon (`orpheus-app daemon`), started by the app and reached through `orpheus.sock` in the data folder. Its log is `daemon.log`, next to it.
- "Quit" in the tray, or closing the window, leaves the agents running. "Quit and stop agents" ends them and the daemon. Notifications are only shown while the app is open.
- A conversation that ended can be resumed from its card.
- Agent states come from the agent's own hooks, passed in through `--settings` (Claude) or `-c` (Codex), so your user configuration is never touched.
- Codex asks you to review hooks it hasn't seen: choose to trust them the first time, or its states and questions won't reach the card.
- There are no built-in bots: create yours on the Bots screen. Each one lives in `~/.orpheus/bots/<name>/` (`bot.json`, `SOUL.md`, `MEMORY.md`). Deleting a bot moves its folder to `~/.orpheus/deleted-bots/`.
- Claude's permission requests and questions can be answered on the card or on the agent screen, and the terminal dialog keeps working.
- Codex's permission requests can be answered there too. Codex shows its own dialog only after "Answer in terminal". Plain terminals are answered in the terminal only.
- The Info tab of an agent shows its memory files, context in use, rules, skills, MCP servers and hooks. It only reads them, and never shows MCP arguments, environment variables or headers. Skills, servers and hooks that come from plugins are not listed.
- Spend is read from the transcripts at the end of each turn, subagents included. Amounts are estimates from list prices, which you can change in Settings; a subscription is not billed per token.
- "Save tokens" (per task, or by default in Settings) picks a cheaper model and effort, asks for short answers and limits messages between bots. With it on by default, fewer agents can run at once. Spend can be filtered to compare the two.
- A coordinator (the Coordinate switch on a new task) splits its task between worker agents with `orpheus worker`, then ends its turn. Each worker reports once with `orpheus worker done`, which wakes the coordinator; so does a worker that exits, stays silent, waits 10 minutes for an answer or prints nothing for 30 minutes mid-turn (both times can be changed in Settings). Workers share its folder or get a branch of their own, at most 4 at once (2 when saving tokens).
- A `.orpheus.toml` at the root of a project prepares each new worktree. Its commands run only after you approve them on the New task screen, and again if they change. `setup` runs in the task's terminal before the agent; if it fails, Enter retries it and `s` then Enter starts the agent without it. `archive` runs before the worktree is removed. `shared` paths are linked from the main checkout and `copy` files are copied, both of them ignored by git:

  ```toml
  setup = "npm install"
  archive = "docker compose down"
  shared = ["node_modules"]
  copy = [".env"]
  ```
- A race gives the same task to 2 to 4 agents (2 when saving tokens), each on its own `race/` branch. Picking one stops and archives the others and removes their worktrees; their branches stay.
- Comments left on the diff are sent to the agent as one instruction.
- On a new task, "From an issue" fills the prompt with an open issue of the project (through `gh`), names the branch `issue-<n>-<title>` and makes the pull request close it.
- Files dropped on the new task prompt or the reply box are written there as paths; a pasted image is saved in `attachments/`, in the data folder, first. Claude may ask before reading a file outside the task folder.
- With "Auto-fix CI" on (per task, or for new tasks in Settings), GitHub is asked every 3 minutes and new failed checks and collaborators' comments are sent to the agent once it is free and every check has finished. It stops after 3 rounds, or when the pull request is merged or closed. An exited agent is left alone.
- Automations run a prompt on a schedule (hourly, daily, weekdays, weekly or cron, in the computer's time), while the daemon is up. An optional precheck command skips the run when it fails. A run is also skipped while the previous one is still at work or the limit of agents is reached; a finished one is stopped to make room, and its card can be resumed. A run missed by less than 30 minutes happens when the daemon starts. The project's `.orpheus.toml` commands must already be trusted.
- The PR tab of a task with a worktree lists the checks of its pull request and the unresolved review comments, read with `gh`. What you pick is sent as one instruction, with the end of each failed GitHub Actions log, and an agent that has exited is resumed to receive it. Comments from people who are not collaborators start unchecked.
- "Approve and merge" uses `gh pr merge` when there is an open pull request. Otherwise it runs `git merge --no-ff` into the branch the worktree was created from, and aborts the merge on conflict.
- Worktrees live in `~/.orpheus/worktrees/` (configurable in Settings), and the database and settings in `~/.local/share/orpheus/`.
- `ORPHEUS_HOME=<folder>` keeps everything inside a single folder.
- Without `libayatana-appindicator` the app runs with no tray icon.

## Shortcuts

| Keys | Action |
|---|---|
| `Ctrl N` | new task |
| `Ctrl K` | search |
| `Alt N` | jump to the agent that has been waiting the longest |
| `Alt B` | board |
| `Alt A` | automations |

They can be changed in Settings.

## Messaging

From inside an agent:

```sh
orpheus send --to bot:<name> --type question --subject "..." --body "..."
orpheus send --to bot:<name> --type handoff --worktree my-branch --body-file PLAN.md
orpheus ls
```

## Tests

```sh
cargo test && cargo clippy --workspace --all-targets -- -D warnings
cd app && npm test && npm run build
```

End-to-end smoke tests run against the real Claude Code and count towards your plan usage.
The folder you pass must be trusted and outside any git repository:

```sh
cargo build -p orpheus-cli && cargo run --example smoke -- <folder>
cargo run --example smoke_question -- <folder>
```

## Not there yet

- Agents that survive a reboot (their conversations can be resumed).
- A mobile app, automations and agents other than Claude Code and Codex. See the [roadmap](ROADMAP.md).
- Windows and macOS.

## License

[MIT](LICENSE)
