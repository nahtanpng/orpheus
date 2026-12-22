//! Names the branch of a new task: the agent's CLI sums the task up, and if it
//! can't, the name comes from the keywords of the title.

use std::time::Duration;

use crate::agent::AgentKind;
use crate::launch::Programs;
use crate::{models, worktree};

/// Creating the task waits this long at most.
const LIMIT: Duration = Duration::from_secs(10);
/// The task as it is sent: what it is about shows at the start.
const PROMPT_CHARS: usize = 500;
/// Replaces Claude Code's own system prompt, which is long and useless here.
const SYSTEM: &str = "You name git branches.";
/// The cheapest Codex model: a branch name needs no more.
const CODEX_MODEL: &str = "gpt-6-luna";
const WORDS: usize = 4;
const TYPES: [&str; 7] = ["feat", "fix", "docs", "refactor", "perf", "test", "chore"];
const ASK: &str = "Name the git branch for the task below. Do not do the task. \
Answer with the name only, as type/short-summary: type is one of feat, fix, docs, refactor, perf, test or chore; \
the summary is 2 to 4 English words in lowercase, joined by hyphens.";
/// Words that say nothing about the task, in English and Portuguese.
const FILLER: &str = "a an and are as at be by for from in into is it of on or please so that the this to we with you \
ao aos as com da das de do dos e em essa esse esta este eu favor na nas no nos o os ou para pode por pra que um uma";

/// A branch name like `fix/login-redirect` for `prompt`.
pub fn branch(programs: &Programs, kind: AgentKind, prompt: &str, title: &str) -> String {
    suggest(programs, kind, prompt).unwrap_or_else(|| keywords(title))
}

/// An empty folder to run in, so the CLI loads no CLAUDE.md or AGENTS.md of the project.
fn scratch_dir() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("orpheus-naming");
    // If it can't be made the CLI fails and the name comes from the keywords.
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn suggest(programs: &Programs, kind: AgentKind, prompt: &str) -> Option<String> {
    if prompt.trim().is_empty() {
        return None;
    }
    let task: String = prompt.chars().take(PROMPT_CHARS).collect();
    let input = format!("{ASK}\n\nTask:\n{task}\n");
    // No tools, hooks, MCP servers or saved session: one short answer.
    let (program, args): (&str, &[&str]) = match kind {
        AgentKind::Claude => (
            &programs.claude,
            &[
                "-p",
                "--model=haiku",
                "--system-prompt",
                SYSTEM,
                "--tools=",
                "--no-session-persistence",
                "--strict-mcp-config",
                "--settings",
                r#"{"disableAllHooks":true}"#,
            ],
        ),
        AgentKind::Codex => (
            &programs.codex,
            &[
                "exec",
                "--ephemeral",
                "--sandbox=read-only",
                "--skip-git-repo-check",
                "--model",
                CODEX_MODEL,
                "-c",
                r#"model_reasoning_effort="low""#,
                "-",
            ],
        ),
        AgentKind::OpenCode | AgentKind::Antigravity | AgentKind::Shell => return None,
    };
    let out = models::capture(program, args, &input, &scratch_dir(), LIMIT).ok()?;
    valid(&out)
}

/// The answer, if it is a name and nothing else.
fn valid(answer: &str) -> Option<String> {
    let name = answer.trim().trim_matches('`');
    let (kind, summary) = name.split_once('/')?;
    let word = |w: &str| {
        !w.is_empty()
            && w.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    };
    (TYPES.contains(&kind) && summary.len() <= 40 && summary.split('-').all(word))
        .then(|| name.to_string())
}

/// The first words of the title that mean something.
fn keywords(title: &str) -> String {
    let slug = worktree::slug(title);
    let filler: Vec<&str> = FILLER.split_whitespace().collect();
    let words: Vec<&str> = slug
        .split('-')
        .filter(|w| !filler.contains(w))
        .take(WORDS)
        .collect();
    if words.is_empty() {
        slug
    } else {
        words.join("-")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::script;

    #[test]
    fn only_a_bare_branch_name_is_taken() {
        assert_eq!(
            valid("`fix/login-redirect`\n").as_deref(),
            Some("fix/login-redirect")
        );
        for answer in [
            "",
            "Fix the login",
            "fix/Login",
            "wip/login",
            "fix/",
            "fix/a--b",
            "Sure: fix/login",
            "fix/../x",
        ] {
            assert_eq!(valid(answer), None, "{answer}");
        }
    }

    #[test]
    fn keywords_skip_the_filler_words() {
        assert_eq!(
            keywords("Melhorar SEO do site do orpheus e responsividade"),
            "melhorar-seo-site-orpheus"
        );
        assert_eq!(keywords("Fix the login"), "fix-login");
        assert_eq!(keywords("para o"), "para-o");
    }

    #[test]
    fn the_cli_names_the_branch_and_keywords_cover_its_failure() {
        let dir = tempfile::tempdir().unwrap();
        let fake = dir.path().join("fake-claude");
        let named = |body: &str| {
            script(&fake, body);
            let programs = Programs {
                claude: fake.to_string_lossy().into_owned(),
                ..Programs::default()
            };
            branch(
                &programs,
                AgentKind::Claude,
                "Fix the login",
                "Fix the login",
            )
        };
        assert_eq!(
            named("#!/bin/sh\ncat >/dev/null\necho fix/login-redirect\n"),
            "fix/login-redirect"
        );
        assert_eq!(named("#!/bin/sh\nexit 1\n"), "fix-login");
    }
}
