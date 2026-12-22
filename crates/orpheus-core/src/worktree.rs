//! Git worktrees, always through the command line.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

pub fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = crate::platform::command("git")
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
    // Git prints `C:/Users/x` on Windows; the rest of the system uses `C:\Users\x`.
    Ok(crate::platform::native_path(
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

/// The repository's main branch, among the local ones: what `origin` points at,
/// else the usual names.
pub fn default_branch(repo: &Path) -> Option<String> {
    let of_origin = git(
        repo,
        &["symbolic-ref", "--quiet", "refs/remotes/origin/HEAD"],
    )
    .ok()
    .and_then(|r| {
        r.trim()
            .strip_prefix("refs/remotes/origin/")
            .map(String::from)
    });
    let configured = git(repo, &["config", "--get", "init.defaultBranch"])
        .ok()
        .map(|b| b.trim().to_string());
    of_origin
        .into_iter()
        .chain(["main".into(), "master".into()])
        .chain(configured)
        .find(|b| branch_exists(repo, b))
}

/// A branch left alone this long is stale.
const STALE_SECS: u64 = 30 * 24 * 60 * 60;

/// Branches hardly anyone would start from: merged into `default`, deleted on
/// the remote, or without commits for a month. `now` is in seconds.
pub fn older_branches(repo: &Path, default: Option<&str>, now: u64) -> Vec<String> {
    let merged = default
        .and_then(|d| {
            let merged = format!("--merged=refs/heads/{d}");
            let format = "--format=%(refname:lstrip=2)";
            git(repo, &["for-each-ref", &merged, format, "refs/heads"]).ok()
        })
        .unwrap_or_default();
    let format = "--format=%(refname:lstrip=2)%09%(committerdate:unix)%09%(upstream:track)";
    let all = git(
        repo,
        &[
            "for-each-ref",
            "--sort=-committerdate",
            format,
            "refs/heads",
        ],
    )
    .unwrap_or_default();
    all.lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let name = fields.next()?;
            let at: u64 = fields.next()?.parse().ok()?;
            let gone = fields.next() == Some("[gone]");
            let older =
                gone || now.saturating_sub(at) > STALE_SECS || merged.lines().any(|m| m == name);
            (older && default != Some(name)).then(|| name.to_string())
        })
        .collect()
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
    crate::platform::wait_until_free(dir);
    crate::project_config::unlink_shared(repo, dir);
    let dir = dir.to_str().context("worktree path is not UTF-8")?;
    let mut args = vec!["worktree", "remove"];
    if force {
        args.push("--force");
    }
    args.push(dir);
    git(repo, &args)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(dir: &Path, message: &str) {
        let who = ["-c", "user.name=t", "-c", "user.email=t@t"];
        let args = ["commit", "-q", "--allow-empty", "-m", message];
        git(dir, &[&who[..], &args[..]].concat()).unwrap();
    }

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q", "-b", "trunk"]).unwrap();
        commit(dir.path(), "first");
        dir
    }

    fn now() -> u64 {
        crate::now_ms() / 1000
    }

    #[test]
    fn the_default_branch_is_the_main_one_not_the_checked_out_one() {
        let dir = repo();
        git(dir.path(), &["branch", "main"]).unwrap();
        git(dir.path(), &["checkout", "-q", "-b", "feat/x"]).unwrap();
        assert_eq!(default_branch(dir.path()).as_deref(), Some("main"));
        // What `origin` says wins over the usual names.
        git(
            dir.path(),
            &[
                "symbolic-ref",
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/trunk",
            ],
        )
        .unwrap();
        assert_eq!(default_branch(dir.path()).as_deref(), Some("trunk"));
    }

    #[test]
    fn merged_and_stale_branches_are_older() {
        let dir = repo();
        git(dir.path(), &["branch", "merged"]).unwrap();
        git(dir.path(), &["checkout", "-q", "-b", "open"]).unwrap();
        commit(dir.path(), "work");
        assert_eq!(older_branches(dir.path(), Some("trunk"), now()), ["merged"]);
        let later = now() + STALE_SECS + 60;
        let mut old = older_branches(dir.path(), Some("trunk"), later);
        old.sort();
        assert_eq!(old, ["merged", "open"]);
    }
}
