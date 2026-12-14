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
- [ ] Races: the same task on several agents, then pick the best diff (M).
- [ ] Orchestrator mode: one bot splits the work and coordinates the others (L).

Races and orchestrator mode spend more tokens and should respect token saving mode.

## Phase 4: Accounts and reach

- [ ] Sign in with an Orpheus account (M/L).
- [ ] Sync across machines (L). Start with settings and bots; memories and history later.
- [ ] Mobile app to follow and answer agents (L). Builds on the daemon.
- [ ] macOS, then Windows (L).

Sign-in and sync need a server, with hosting costs and responsibility for user data. Code and conversations may contain secrets, so how that data is protected must be defined before implementation.
