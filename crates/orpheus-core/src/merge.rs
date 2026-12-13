//! "Approve and merge": through the open PR if there is one, otherwise locally into the base.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::worktree::{current_branch, git};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocker {
    /// There are uncommitted changes in the agent's worktree.
    Dirty,
    /// The branch has commits the PR hasn't seen yet.
    Unpushed,
    /// The base branch is not checked out in the project folder.
    NotOnBase,
    /// The project folder has uncommitted changes.
    BaseDirty,
    /// There are no new commits.
    Empty,
}

#[derive(Debug, Clone, Serialize)]
pub struct MergePlan {
    pub branch: String,
    pub base: String,
    pub pr: Option<u64>,
    pub pr_url: Option<String>,
    pub head: String,
    pub commits: u32,
    pub blocker: Option<Blocker>,
}

#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    #[default]
    Merge,
    Squash,
    Rebase,
}

struct Pr {
    number: u64,
    url: String,
    base: String,
    head: String,
}

fn open_pr(repo: &Path, branch: &str) -> Option<Pr> {
    let out = Command::new("gh")
        .args([
            "pr",
            "view",
            branch,
            "--json",
            "number,state,url,baseRefName,headRefOid",
        ])
        .env("GH_PROMPT_DISABLED", "1")
        .current_dir(repo)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let v: Value = serde_json::from_slice(&out.stdout).ok()?;
    (v["state"] == "OPEN").then_some(Pr {
        number: v["number"].as_u64()?,
        url: v["url"].as_str()?.to_string(),
        base: v["baseRefName"].as_str()?.to_string(),
        head: v["headRefOid"].as_str()?.to_string(),
    })
}

fn is_dirty(dir: &Path, untracked: &str) -> Result<bool> {
    Ok(!git(dir, &["status", "--porcelain", untracked])?
        .trim()
        .is_empty())
}

pub fn plan(repo: &Path, tree: &Path, branch: &str, base: &str) -> Result<MergePlan> {
    let head = git(tree, &["rev-parse", "HEAD"])?.trim().to_string();
    if current_branch(tree).as_deref() != Some(branch) {
        bail!("the worktree is no longer on branch {branch}");
    }
    let range = format!("refs/heads/{base}..refs/heads/{branch}");
    let commits = git(repo, &["rev-list", "--count", &range])?
        .trim()
        .parse()
        .unwrap_or(0);
    let pr = open_pr(repo, branch);
    let base = pr
        .as_ref()
        .map_or_else(|| base.to_string(), |p| p.base.clone());
    let blocker = if is_dirty(tree, "--untracked-files=all")? {
        Some(Blocker::Dirty)
    } else if let Some(pr) = &pr {
        (pr.head != head).then_some(Blocker::Unpushed)
    } else if commits == 0 {
        Some(Blocker::Empty)
    } else if current_branch(repo).as_deref() != Some(base.as_str()) {
        Some(Blocker::NotOnBase)
    } else if is_dirty(repo, "--untracked-files=no")? {
        Some(Blocker::BaseDirty)
    } else {
        None
    };
    Ok(MergePlan {
        branch: branch.to_string(),
        base,
        pr: pr.as_ref().map(|p| p.number),
        pr_url: pr.map(|p| p.url),
        head,
        commits,
        blocker,
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct PrDraft {
    pub body: String,
    pub base: String,
}

/// What the pull request form starts with: the agent's last message and the commits.
pub fn pr_draft(repo: &Path, branch: &str, base: &str, summary: &str) -> Result<PrDraft> {
    let range = format!("refs/heads/{base}..refs/heads/{branch}");
    let commits = git(repo, &["log", "--reverse", "--format=- %s", &range])?;
    let body = [summary.trim(), commits.trim()]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    Ok(PrDraft {
        body,
        base: base.to_string(),
    })
}

/// Pushes the branch and opens a pull request into the base. Returns its URL.
pub fn create_pr(
    repo: &Path,
    plan: &MergePlan,
    title: &str,
    body: &str,
    draft: bool,
) -> Result<String> {
    if title.trim().is_empty() {
        bail!("write a title for the pull request");
    }
    if plan.pr.is_some() {
        bail!("there is already an open pull request for this branch");
    }
    if plan.blocker == Some(Blocker::Dirty) {
        bail!("commit the changes in the worktree first");
    }
    if plan.commits == 0 {
        bail!("there are no new commits to open a pull request with");
    }
    if git(repo, &["remote", "get-url", "origin"]).is_err() {
        bail!("the project has no remote named origin");
    }
    git(repo, &["push", "-u", "origin", &plan.branch])?;
    let mut args = vec![
        "pr".to_string(),
        "create".into(),
        format!("--base={}", plan.base),
        format!("--head={}", plan.branch),
        format!("--title={}", title.trim()),
        format!("--body={body}"),
    ];
    if draft {
        args.push("--draft".into());
    }
    let out = Command::new("gh")
        .args(&args)
        .env("GH_PROMPT_DISABLED", "1")
        .current_dir(repo)
        .output()
        .context("running gh")?;
    if !out.status.success() {
        bail!(
            "gh pr create: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .rev()
        .find(|l| l.starts_with("https://"))
        .unwrap_or_default()
        .to_string())
}

pub fn execute(repo: &Path, plan: &MergePlan, method: Method) -> Result<()> {
    if let Some(blocker) = plan.blocker {
        bail!("cannot merge now: {blocker:?}");
    }
    if let Some(number) = plan.pr {
        let flag = match method {
            Method::Merge => "--merge",
            Method::Squash => "--squash",
            Method::Rebase => "--rebase",
        };
        let out = Command::new("gh")
            .args([
                "pr",
                "merge",
                &number.to_string(),
                flag,
                "--match-head-commit",
                &plan.head,
            ])
            .env("GH_PROMPT_DISABLED", "1")
            .current_dir(repo)
            .output()
            .context("running gh")?;
        if !out.status.success() {
            bail!(
                "gh pr merge: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        return Ok(());
    }
    if let Err(e) = git(repo, &["merge", "--no-ff", "--no-edit", &plan.head]) {
        let conflict = git(repo, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_ok();
        if conflict {
            git(repo, &["merge", "--abort"])?;
            bail!(
                "conflict: the merge was aborted and {} was left as it was",
                plan.base
            );
        }
        return Err(e);
    }
    Ok(())
}
