# Orpheus user guide

**English** · [Português](guide.pt-BR.md) · [Back to README](../README.md)

## Features

- **Board:** Cards in Your turn, Working, Done and Idle. A coordinator and its workers share a card, and so do the agents of a race.
- **Orchestration:** A canvas with each main agent linked to the ones it started, and their chat beside it.
- **Agents:** Claude Code, Codex and a plain terminal, each in the project folder or in a git worktree of its own.
- **Project terminals:** Shells at the root of a project, apart from its tasks.
- **Review:** A diff with line comments, pull requests, checks and review comments, and merging.
- **Bots:** Agents you define, with their own instructions and memory, that message each other.
- **Teams:** Coordinators with workers, and races between 2 to 4 agents.
- **Automations:** Prompts that run on a schedule.
- **Spend:** Estimated spend, plan limits and a token saving mode.

![A finished task, with the agent's terminal beside the diff, using made-up data](images/review.png)

## Installation

Download the package for your system from the [latest release](https://github.com/nahtanpng/orpheus/releases/latest); see [which file to take](../README.md#installation). You can also [build Orpheus from source](../README.md#build-from-source).

### First launch

1. **Add a project:** pick a folder with a git repository.
2. **Create a task:** describe what you want and the agent starts on a separate branch.
3. **Answer when it lights up:** when an agent needs you, the lyre string turns amber.

Codex asks you to review hooks it hasn't seen: choose to trust them the first time, or its states and questions won't reach the card.

There are no built-in bots: create yours on the Bots screen.

### Updates

Installed from a release, Orpheus looks for a new version when it opens and every 6 hours, downloads it in the background and shows “Restart to update” in the sidebar. Nothing restarts until you click it. A `.deb` or `.rpm` install asks for your password. A build from source doesn't update itself: pull the repository and build again.

Updating doesn't stop agents or project terminals. If some are still running on the previous version, Orpheus says so: use “Quit and stop agents” in the tray when they finish, then open it again.

## Usage

### New tasks

- On a new task, the agent, model, effort, mode and base branch are dropdowns under the prompt. A worktree starts from the repository's main branch (what `origin/HEAD` points at, else `main` or `master`), whatever is checked out; branches that are merged, deleted on the remote or untouched for 30 days are behind “older branches”. You can type the name of the new branch; left empty, the task’s own CLI names it from the prompt (like `fix/login-redirect`, using Haiku on Claude Code), and if that fails it is made of the keywords of the first line.
- The model lists, on a new task and in Settings, come from the installed CLI (`codex debug models`, and a `list_models` request to Claude Code, which makes no API turn), with a built-in list when it can't be asked. A name can be typed when the search matches nothing.
- "From an issue" fills the prompt with an open issue of the project (through `gh`), names the branch `issue-<n>-<title>` and makes the pull request close it.
- Files dropped on the new task prompt or on an agent's terminal are written there as paths; a pasted image is saved in `attachments/`, in the data folder, first. In an agent's terminal `Ctrl V` pastes; a plain terminal keeps that key for the program in it, so paste with `Ctrl Shift V` there. Claude may ask before reading a file outside the task folder.

### States and questions

- Agent states come from the agent's own hooks, passed in through `--settings` (Claude) or `-c` (Codex), so your user configuration is never touched.
- Claude's permission requests and questions can be answered on the card or on the agent screen, and the terminal dialog keeps working. On the agent screen, “Deny with a note…” and “Answer with a note…” send your own text back.
- Codex's permission requests can be answered there too. Codex shows its own dialog only after "Answer in terminal". Plain terminals are answered in the terminal only.
- A conversation that ended can be resumed from its card.

### The agent screen

- The agent screen is the terminal: you write at the agent's own prompt (a Claude task can be shown as a chat instead, below). A sidebar on the right has the tabs Info, Diff and PR. Drag its edge to resize it (the diff keeps a width of its own), “Expand” gives the diff the whole screen, and in a window narrower than about 1100 px the sidebar opens over the terminal. A plain terminal task has only Info.
- A Claude task has a "Chat | Terminal" switch, remembered for all of them; the terminal is the default. The chat is the same session: it is read from Claude's transcript and what you send is typed into the terminal, so answers arrive whole, not word by word. Tools are one line each (click for the output), edits link to the Diff tab, subagents open apart, and permissions and questions are answered there. Login, folder trust, plan approval, multiple questions and menus stay in the terminal; the chat says when it is waiting there. A message sent while Claude works is queued by Claude, and Stop (`Esc`) interrupts the turn. An exited task keeps its whole conversation, also after the daemon restarts, and sending a message resumes it; opening a task never does.
- To edit by hand, a task has **Open in editor** (the chevron picks another editor; Settings, Editor sets the command, such as `zed` or `code -n`) and an **Editor** view next to Chat and Terminal. The Editor view is VS Code (code-server) running on your computer, on the task's folder; the first time it is downloaded from the Editor page of Settings (about 220 MB, checked against a fixed checksum). It listens only on `127.0.0.1`, keeps up to 3 tasks open at once, and shares its settings and extensions between tasks. The agent and you edit the same files on disk, so Diff and the pull request see both; while the agent works, the Editor view says so and offers Pause.
- The Info tab shows the task's folder, branch and spend, its coordinator, workers and bot messages, and the memory files, context in use, rules, skills, MCP servers and hooks that shape the agent. It only reads them, and never shows MCP arguments, environment variables or headers. Skills, servers and hooks that come from plugins are not listed.

### Project terminals

- The terminal icon on a project in the sidebar, “New terminal” in its right-click menu, or “New terminal in <project>” in the search (`Ctrl K`) opens a shell at the root of the project. A project can have several; they are listed under it, after its tasks.
- They are not tasks: they have no card, don't count towards the limit of agents and never notify you. For a terminal in a worktree or with a card of its own, create a task with the agent Terminal.
- “Close” on its screen, or the X in the sidebar, ends the shell and what runs in it at once, without asking. A shell that exits leaves the list by itself. Terminals stay open when you close the window, but not when the daemon stops.

### Review, pull requests and merging

- Comments left on the diff are sent to the agent as one instruction.
- The PR tab of a task with a worktree lists the checks of its pull request and the unresolved review comments, read with `gh`. What you pick is sent as one instruction, with the end of each failed GitHub Actions log, and an agent that has exited is resumed to receive it. Comments from people who are not collaborators start unchecked.
- "Approve and merge" uses `gh pr merge` when there is an open pull request. Otherwise it runs `git merge --no-ff` into the branch the worktree was created from, and aborts the merge on conflict.
- With "Auto-fix CI" on (per task, or for new tasks in Settings), GitHub is asked every 3 minutes (changeable in Settings) and new failed checks and collaborators' comments are sent to the agent once it is free and every check has finished. It stops after 3 rounds, or when the pull request is merged or closed. An exited agent is left alone.

### Coordinators and races

- A coordinator (“Coordinate” on a new task) splits its task between worker agents with `orpheus worker`, then ends its turn. Each worker reports once with `orpheus worker done`, which wakes the coordinator; so does a worker that exits, stays silent, waits 10 minutes for an answer or prints nothing for 30 minutes mid-turn (both times can be changed in Settings). Workers share its folder or get a branch of their own, at most 4 at once (2 when saving tokens).
- A race gives the same task to 2 to 4 agents (2 when saving tokens), each on its own `race/` branch. Picking one stops and archives the others and removes their worktrees; their branches stay.

### The Orchestration screen

- It draws every coordinator with its workers, and every bot with the sessions it opened by messaging another bot, from left to right. A solid line is a worker, a dashed one a message or a hand-off. Agents with no links stay on the board only.
- Drag the background to move around and use the wheel to zoom. Cards can be dragged too, and stay where you leave them; the buttons in the corner zoom, fit everything, or put the moved cards back in place.
- Click a card to open that agent in a sidebar, without leaving the canvas: Claude's chat, with a switch to its terminal, or the terminal of any other agent. While the terminal shows there, it takes the width of the sidebar. `Esc` closes the sidebar, except while you type.

### Automations

Automations run a prompt on a schedule (hourly, daily, weekdays, weekly or cron, in the computer's time), while the daemon is up. An optional precheck command skips the run when it fails. A run is also skipped while the previous one is still at work or the limit of agents is reached; a finished one is stopped to make room, and its card can be resumed. A run missed by less than 30 minutes happens when the daemon starts. The project's `.orpheus.toml` commands must already be trusted.

### Spend and limits

- Spend is read from the transcripts at the end of each turn, subagents included. Amounts are estimates from list prices, which you can change in Settings; a subscription is not billed per token.
- "Plan limits", on the Spend screen, shows how much of the Claude and Codex plan limits is used and when each window resets, with a warning from 80% there and in the sidebar; at 100% the cards of stopped agents say when. The numbers are the ones the agents get with their answers: Claude Code hands them to a status line that Orpheus sets (claude.ai Pro and Max plans; yours still runs and is what you see), and Codex writes them in its transcripts, read at the end of each turn. No credentials are read.
- "Save tokens" (per task, or by default in Settings) picks a cheaper model and effort, asks for short answers and limits messages between bots. With it on by default, fewer agents can run at once. Spend can be filtered to compare the two.

## Bots and messaging

Each bot lives in `~/.orpheus/bots/<name>/` (`bot.json`, `SOUL.md`, `MEMORY.md`). Deleting a bot moves its folder to `~/.orpheus/deleted-bots/`.

From inside an agent:

```sh
orpheus send --to bot:<name> --type question --subject "..." --body "..."
orpheus send --to bot:<name> --type handoff --worktree my-branch --body-file PLAN.md
orpheus ls
```

## Keyboard shortcuts

| Keys | Action |
|---|---|
| `Ctrl N` | new task |
| `Ctrl K` | search |
| `Alt N` | jump to the agent that has been waiting the longest |
| `Alt B` | board |
| `Alt A` | automations |
| `Ctrl Shift B` | show or hide the agent's sidebar |

They can be changed in Settings.

## Background daemon

- Agents run in a background daemon (`orpheus-app daemon`), started by the app and reached through `orpheus.sock` in the data folder. Its log is `daemon.log`, next to it.
- "Quit" in the tray, or closing the window, leaves the agents and project terminals running. "Quit and stop agents" ends them and the daemon. Notifications are only shown while the app is open.

## Configuration

### Where things are kept

- Worktrees live in `~/.orpheus/worktrees/` (configurable in Settings), bots in `~/.orpheus/bots/`, and the database and settings in `~/.local/share/orpheus/`. On Windows, `~` is your user folder and the database and settings are in `%LOCALAPPDATA%\orpheus\`.
- The app is in English or Brazilian Portuguese. It follows the system's language until you pick one in Settings, Language; the tray and the notifications follow the same choice.
- `ORPHEUS_HOME=<folder>` keeps everything inside a single folder.

### Project setup: `.orpheus.toml`

A `.orpheus.toml` at the root of a project prepares each new worktree. Its commands run only after you approve them on the New task screen, and again if they change. `setup` runs in the task's terminal before the agent; if it fails, Enter retries it and `s` then Enter starts the agent without it. `archive` runs before the worktree is removed. `shared` paths are linked from the main checkout and `copy` files are copied, both of them ignored by git:

```toml
setup = "npm install"
archive = "docker compose down"
shared = ["node_modules"]
copy = [".env"]
```

## Troubleshooting

### The app doesn't start

If Orpheus reports that the daemon did not start, look at `daemon.log` in the data folder.

### No tray icon

Without `libayatana-appindicator` the app runs with no tray icon. Install it and open Orpheus again.

### Codex cards don't change state

Codex runs only the hooks you have trusted. Trust the Orpheus hooks when Codex asks you to review them.

## Limitations

- Linux (x86-64) and macOS have installers. Windows runs from a build from source, with no installer or automatic updates yet.
- On Windows, [Git for Windows](https://gitforwindows.org/) is required: project commands run in its Git Bash (set `ORPHEUS_SHELL` to use another `bash.exe`). Turn on `git config --global core.longpaths true` if worktree paths get long. A shared folder (`shared` in `.orpheus.toml`) becomes a symlink, or a junction when Windows doesn't allow symlinks, and a shared file a symlink or, failing that, a copy.
- Archiving a task that has a worktree stops its agent first on Windows, because Windows can't delete a folder a process is working in.
- The macOS app isn't signed by Apple, so it has to be allowed by hand the first time.
- Agents don't survive a reboot (their conversations can be resumed).
- Claude Code and Codex are the only supported agents.
- There is no mobile app.

See the [roadmap](../ROADMAP.md).

## Contributing

Found a bug or have an idea? [Open an issue](https://github.com/nahtanpng/orpheus/issues/new). To run Orpheus in development, run the tests, or send a pull request, see [CONTRIBUTING.md](../CONTRIBUTING.md).

## License

Copyright © 2026 Nathan Ferreira. Licensed under the [MIT License](../LICENSE).
