# Orpheus roadmap

Estimated effort: **S** small, **M** medium, **L** large. Phases are listed in proposed priority order.

## Phase 1: Reliability

- [x] Resume conversations after restarting the app (M). `session_id` is already saved, which gives Claude a starting point.
- [x] Agents survive closing the window (L). Requires splitting the `Hub` into a daemon.
- [x] Archived tasks screen (S). The backend can already unarchive.

## Phase 2: UI/UX and daily workflow

- [x] Each project's sessions in the sidebar, expandable, with the state dot and direct access (S).
- [x] Settings screen: default agent, model and effort, notifications, shortcuts and worktrees folder (M).
- [x] Choose model and effort on a new task (S).
- [x] Choose the worktree's base branch (S).
- [x] Open a pull request from the app (M).
- [x] Comment on the diff and send it back to the agent (M).
- [x] Codex states and questions on the card (M/L, depends on what Codex exposes).
- [x] AI info tabs on the agent screen, like Orca: memory (CLAUDE.md / AGENTS.md / bot MEMORY.md), context in use, rules, skills, MCP servers and hooks (M).

## Phase 3: Differentiators

- [x] Spend tracking per task, bot and project (M). Comes before token saving mode, so its effect can be measured.
- [x] Token saving mode, global or per task (M):
  - cheaper model and effort;
  - lower limit on messages between bots;
  - lower limit on concurrent agents;
  - shorter answers, requested in the system prompt.
- [x] Races: the same task on several agents, then pick the best diff (M).
- [x] Orchestrator mode: one bot splits the work and coordinates the others (L).

Races and orchestrator mode spend more tokens and should respect token saving mode.

## Phase 4: Workflow, like Orca

Taken from [Orca](https://github.com/stablyai/orca), the reference for how Orpheus should work. Only what fits Orpheus (daemon, board, bots, `orpheus` CLI) is listed. Items are numbered in the order they should be built, one pull request each.

### 4a: Close the task loop

- [x] 1. Worktree setup per project (S/M). `.orpheus.toml` at the repository root:
  - `setup`, run in the task's terminal before the agent; a failure shows on the card and can be retried;
  - `archive`, run before the worktree is removed;
  - `shared`, folders linked from the main checkout (`node_modules`, `.cache`);
  - `copy`, ignored files copied into the worktree (`.env`).

  Starts at `worktree::create` and `worktree::remove`.
- [x] 2. Send failing CI checks and PR review comments back to the agent (M). A PR tab on the agent screen, filled through `gh`, with the tail of failed logs. "Send to agent" builds one instruction, like diff comments do. Builds on `merge.rs`.
- [x] 3. Start a task from a GitHub issue (M). The issue becomes the prompt and names the branch `issue-<n>-<slug>`; the card shows the link and the pull request closes the issue.
- [x] 4. Drag files and images into the new task prompt and the reply box (S). Files are copied into the worktree and their paths added to the text.

### 4b: Run without you watching

- [x] 5. Automations (M). Scheduled prompts per project, run by the daemon: hourly, daily, weekdays, weekly or cron, with a time zone. An optional precheck command skips the run when it fails. Run history, a screen and `orpheus automation`. Respects token saving and the limit of concurrent agents.
- [x] 6. Event triggers (M, needs 2 and 5). A task with "Auto-fix CI" on gets failed checks and review comments without being asked. The daemon polls `gh` only while there are open pull requests.
- [x] 7. Tell a coordinator about a worker that is stuck (S). A turn that ends without a report was already reminded once; this covers one that waits for an answer or goes quiet. Builds on `hub/workers.rs`.
- [ ] 8. Usage limits (M). How much of the Claude and Codex plan limits is used and when they reset, next to spend, with a warning from 80%. The source of each provider's numbers has to be confirmed first.

### 4c: More agents and more room

- [ ] 9. More CLI agents through a generic agent definition (L). `~/.orpheus/agents/<id>.toml` gives the command, arguments, how to resume, choose a model and pass the prompt, and which hooks it has. Claude and Codex become built-in definitions, OpenCode and Gemini come next. Agents without hooks get their state from terminal activity. Saved tasks have to be migrated.
- [ ] 10. Split panes: terminal, diff, info and another agent side by side (L).
- [ ] 11. Worktree cleanup (S/M). List the worktrees of archived and merged tasks with size and git state, preview, then remove. Branches with unmerged commits are never deleted.
- [ ] 12. Several accounts per provider (M, needs 8). Choose one per task and optionally move to the next when a limit is reached.

## Phase 5: Accounts and reach

- [ ] Sign in with an Orpheus account (M/L).
- [ ] Sync across machines (L). Start with settings and bots; memories and history later.
- [ ] Mobile app to follow and answer agents (L). Builds on the daemon.
- [ ] macOS, then Windows (L).
- [ ] Run on an SSH host or a remote server (L).
- [ ] Talk to bots from outside the app: Telegram first, then Slack (M/L).
- [ ] A browser in each worktree, so the agent can see what it is building (L). Needs split panes.

Sign-in and sync need a server, with hosting costs and responsibility for user data. Code and conversations may contain secrets, so how that data is protected must be defined before implementation. Bot connectors send them outside the machine, so the same applies.
