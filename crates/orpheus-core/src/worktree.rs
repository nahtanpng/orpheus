//! Git worktrees, always through the command line.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};

pub fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .args(["-c", "core.quotepath=false"])
        .args(args)
        .current_dir(dir)
        .output()
        .context("running git")?;
    if !out.status.success() {
        bail!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn repo_root(dir: &Path) -> Result<PathBuf> {
    Ok(PathBuf::from(
        git(dir, &["rev-parse", "--show-toplevel"])?.trim_end(),
    ))
}

pub fn head(dir: &Path) -> Option<String> {
    git(dir, &["rev-parse", "--verify", "HEAD"])
        .ok()
        .map(|s| s.trim().to_string())
}

pub fn current_branch(dir: &Path) -> Option<String> {
    let name = git(dir, &["branch", "--show-current"])
        .ok()?
        .trim()
        .to_string();
    (!name.is_empty()).then_some(name)
}

/// Turns a title into a short branch name.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' => 'u',
            'ç' => 'c',
            c => c,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
        if out.len() >= 40 {
            break;
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "task".into()
    } else {
        out.into()
    }
}

fn branch_exists(repo: &Path, branch: &str) -> bool {
    git(
        repo,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    )
    .is_ok()
}

/// Local branches, the most recently committed first.
pub fn branches(repo: &Path) -> Result<Vec<String>> {
    let out = git(
        repo,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            "--format=%(refname:lstrip=2)",
            "refs/heads",
        ],
    )?;
    Ok(out.lines().map(String::from).collect())
}

/// Creates a worktree on a new branch starting at `start`. If the name exists,
/// it gets a number.
pub fn create(repo: &Path, root: &Path, wanted: &str, start: &str) -> Result<(PathBuf, String)> {
    if wanted.starts_with('-') || git(repo, &["check-ref-format", "--branch", wanted]).is_err() {
        bail!("invalid branch name: {wanted}");
    }
    let repo_name = repo
        .file_name()
        .map_or("repo".into(), |n| n.to_string_lossy().into_owned());
    let dir_for = |b: &str| root.join(&repo_name).join(b.replace('/', "-"));
    let mut branch = wanted.to_string();
    let mut n = 2;
    while branch_exists(repo, &branch) || dir_for(&branch).exists() {
        branch = format!("{wanted}-{n}");
        n += 1;
    }
    let dir = dir_for(&branch);
    std::fs::create_dir_all(dir.parent().context("worktree has no parent directory")?)?;
    let dir_str = dir.to_str().context("worktree path is not UTF-8")?;
    git(repo, &["worktree", "add", "-b", &branch, dir_str, start])?;
    Ok((dir, branch))
}

pub fn uncommitted(dir: &Path) -> Result<Vec<String>> {
    let out = git(dir, &["status", "--porcelain", "--untracked-files=all"])?;
    Ok(out
        .lines()
        .filter_map(|l| l.get(3..).map(String::from))
        .collect())
}

/// Without `force` git refuses if there are changes. The branch always stays.
pub fn remove(repo: &Path, dir: &Path, force: bool) -> Result<()> {
    let dir = dir.to_str().context("worktree path is not UTF-8")?;
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(dir);
    git(repo, &args)?;
    Ok(())
}
