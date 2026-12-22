//! `.orpheus.toml`, at the root of a project: how a new worktree is prepared.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

use crate::worktree::git;

pub const FILE: &str = ".orpheus.toml";

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ProjectConfig {
    /// Run in the task's terminal before the agent.
    pub setup: Option<String>,
    /// Run in the worktree before it is removed.
    pub archive: Option<String>,
    /// Ignored files or folders linked from the main checkout.
    pub shared: Vec<String>,
    /// Ignored files copied into the worktree.
    pub copy: Vec<String>,
}

/// The commands a project asks to run, which the user has to approve: the file
/// comes with the repository.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commands {
    pub setup: Option<String>,
    pub archive: Option<String>,
}

impl ProjectConfig {
    pub fn commands(&self) -> Commands {
        Commands {
            setup: self.setup.clone(),
            archive: self.archive.clone(),
        }
    }
}

/// Without the file, an empty configuration.
pub fn load(project: &Path) -> Result<ProjectConfig> {
    let text = match std::fs::read_to_string(project.join(FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(e) => return Err(e).context(format!("reading {FILE}")),
    };
    let mut config: ProjectConfig =
        toml::from_str(&text).with_context(|| format!("reading {FILE}"))?;
    let command = |c: Option<String>| c.filter(|c| !c.trim().is_empty());
    config.setup = command(config.setup);
    config.archive = command(config.archive);
    for path in config.shared.iter_mut().chain(&mut config.copy) {
        *path = relative(path)?;
    }
    Ok(config)
}

/// A path that stays inside the folder it is joined to.
fn relative(path: &str) -> Result<String> {
    let trimmed = path.trim_end_matches('/');
    let plain = Path::new(trimmed)
        .components()
        .all(|c| matches!(c, Component::Normal(n) if n != ".git"));
    if trimmed.is_empty() || !plain || trimmed.contains(['*', '?', '[', '\n']) {
        bail!("{FILE}: {path:?} must be a plain path inside the project");
    }
    Ok(trimmed.to_string())
}

/// The listed paths that exist in the main checkout. One that git doesn't ignore
/// would show up in the diff, so it is refused.
fn present<'a>(project: &Path, paths: &'a [String]) -> Result<Vec<&'a str>> {
    let mut found = Vec::new();
    for path in paths {
        if !project.join(path).exists() {
            continue;
        }
        if git(project, &["check-ignore", "-q", "--", path]).is_err() {
            bail!("{FILE}: {path} has to be ignored by git");
        }
        found.push(path.as_str());
    }
    Ok(found)
}

/// Whether `shared` and `copy` can be applied, before a worktree exists.
pub fn check(project: &Path, config: &ProjectConfig) -> Result<()> {
    present(project, &config.shared)?;
    for path in present(project, &config.copy)? {
        if project.join(path).is_dir() {
            bail!("{FILE}: {path} is a folder; list it under `shared`");
        }
    }
    Ok(())
}

/// Links and copies what the worktree needs. What is already there stays.
pub fn prepare(project: &Path, tree: &Path, config: &ProjectConfig) -> Result<()> {
    let target = |path: &str| -> Result<Option<PathBuf>> {
        let to = tree.join(path);
        if to.symlink_metadata().is_ok() {
            return Ok(None);
        }
        std::fs::create_dir_all(to.parent().context("path without a parent")?)?;
        Ok(Some(to))
    };
    for path in present(project, &config.shared)? {
        if let Some(to) = target(path)? {
            crate::platform::link(&project.join(path), &to)
                .with_context(|| format!("linking {path}"))?;
            ignore_link(tree, path)?;
        }
    }
    for path in present(project, &config.copy)? {
        if let Some(to) = target(path)? {
            std::fs::copy(project.join(path), to).with_context(|| format!("copying {path}"))?;
        }
    }
    Ok(())
}

/// Takes the links of `shared` out of a worktree, leaving what they point to.
/// On Windows git follows a junction when it removes a worktree and deletes the
/// files of the main checkout behind it, so this runs first. It needs no `shared`
/// list that is still right: it also looks at every ignored folder git reports.
pub fn unlink_shared(project: &Path, tree: &Path) {
    #[cfg(windows)]
    {
        let is_link = |p: &Path| {
            p.symlink_metadata()
                .is_ok_and(|m| m.file_type().is_symlink())
        };
        let mut paths: Vec<PathBuf> = Vec::new();
        for place in [project, tree] {
            if let Ok(config) = load(place) {
                paths.extend(config.shared.iter().map(|p| tree.join(p)));
            }
        }
        let listed = git(
            tree,
            &[
                "ls-files",
                "-z",
                "--others",
                "--ignored",
                "--exclude-standard",
                "--directory",
            ],
        )
        .unwrap_or_default();
        paths.extend(
            listed
                .split('\0')
                .map(|p| p.trim_end_matches('/'))
                .filter(|p| !p.is_empty())
                .map(|p| tree.join(p)),
        );
        for link in paths.into_iter().filter(|p| is_link(p)) {
            let _ = std::fs::remove_dir(&link).or_else(|_| std::fs::remove_file(&link));
        }
    }
    #[cfg(not(windows))]
    let _ = (project, tree);
}

/// A pattern such as `node_modules/` matches folders only, so it misses the link.
fn ignore_link(tree: &Path, path: &str) -> Result<()> {
    if git(tree, &["check-ignore", "-q", "--", path]).is_ok() {
        return Ok(());
    }
    let common = git(tree, &["rev-parse", "--git-common-dir"])?;
    let exclude = tree.join(common.trim()).join("info/exclude");
    let mut text = std::fs::read_to_string(&exclude).unwrap_or_default();
    let line = format!("/{path}");
    if text.lines().any(|l| l == line) {
        return Ok(());
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&line);
    text.push('\n');
    std::fs::create_dir_all(exclude.parent().context("path without a parent")?)?;
    std::fs::write(&exclude, text).context("writing info/exclude")?;
    Ok(())
}

/// Runs a shell command in a folder, killing it and what it started after `limit`.
pub fn run(command: &str, dir: &Path, limit: Duration) -> Result<()> {
    // A file rather than a pipe: nothing has to drain it while we wait.
    let mut errors = tempfile::tempfile()?;
    let (mut child, tree) = crate::platform::spawn_tree(
        Command::new(crate::platform::shell_program())
            .args(["-c", command])
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(errors.try_clone()?),
    )?;
    let deadline = Instant::now() + limit;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            tree.kill(&mut child);
            child.wait()?;
            bail!("timed out after {} s", limit.as_secs());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    if status.success() {
        return Ok(());
    }
    let mut text = String::new();
    errors.seek(SeekFrom::Start(0))?;
    errors.take(4096).read_to_string(&mut text).ok();
    bail!("{status}: {}", text.trim());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "-q"]).unwrap();
        std::fs::write(dir.path().join(".gitignore"), "node_modules/\n.env\n").unwrap();
        dir
    }

    fn write(dir: &Path, text: &str) -> Result<ProjectConfig> {
        std::fs::write(dir.join(FILE), text).unwrap();
        load(dir)
    }

    #[test]
    fn reads_the_file_and_keeps_paths_inside_the_project() {
        let dir = repo();
        assert!(load(dir.path()).unwrap().setup.is_none());
        let config = write(
            dir.path(),
            "setup = \"make\"\narchive = \" \"\nshared = [\"a/\"]",
        )
        .unwrap();
        assert_eq!(config.setup.as_deref(), Some("make"));
        assert!(config.archive.is_none());
        assert_eq!(config.shared, ["a"]);
        for bad in ["/etc", "../x", "a/../../x", ".git/config", "", "*.env"] {
            assert!(
                write(dir.path(), &format!("copy = [{bad:?}]")).is_err(),
                "{bad}"
            );
        }
        assert!(write(dir.path(), "setpu = \"make\"").is_err());
    }

    #[test]
    fn refuses_paths_git_would_show_and_folders_to_copy() {
        let dir = repo();
        std::fs::write(dir.path().join("kept.txt"), "").unwrap();
        std::fs::create_dir(dir.path().join("node_modules")).unwrap();
        let checked = |text| check(dir.path(), &write(dir.path(), text).unwrap());
        assert!(checked("copy = [\"kept.txt\"]").is_err());
        assert!(checked("copy = [\"node_modules\"]").is_err());
        // What doesn't exist is left out.
        assert!(checked("copy = [\".env\"]\nshared = [\"node_modules\", \"nope\"]").is_ok());
    }

    #[test]
    fn removing_a_worktree_leaves_what_its_links_point_to() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::platform::canonical(dir.path()).unwrap();
        let project = root.join("project");
        std::fs::create_dir(&project).unwrap();
        for args in [
            &["init", "-q", "-b", "main"][..],
            &["config", "user.email", "t@t"],
            &["config", "user.name", "t"],
            &["config", "core.autocrlf", "false"],
        ] {
            git(&project, args).unwrap();
        }
        std::fs::write(project.join(".gitignore"), "deps/\n").unwrap();
        std::fs::create_dir(project.join("deps")).unwrap();
        std::fs::write(project.join("deps/lib"), "lib").unwrap();
        git(&project, &["add", "."]).unwrap();
        git(&project, &["commit", "-q", "-m", "init"]).unwrap();

        let tree = root.join("tree");
        git(
            &project,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feat",
                tree.to_str().unwrap(),
            ],
        )
        .unwrap();
        let config = ProjectConfig {
            shared: vec!["deps".into()],
            ..Default::default()
        };
        prepare(&project, &tree, &config).unwrap();
        assert_eq!(
            std::fs::read_to_string(tree.join("deps/lib")).unwrap(),
            "lib"
        );

        crate::worktree::remove(&project, &tree, false).unwrap();
        assert!(!tree.exists());
        assert_eq!(
            std::fs::read_to_string(project.join("deps/lib")).unwrap(),
            "lib"
        );
    }

    #[test]
    fn a_command_is_stopped_when_it_takes_too_long() {
        let dir = tempfile::tempdir().unwrap();
        let limit = Duration::from_millis(300);
        assert!(run("true", dir.path(), limit).is_ok());
        let failed = run("echo boom >&2; exit 3", dir.path(), limit).unwrap_err();
        assert!(failed.to_string().contains("boom"));
        let slow = run("sleep 30", dir.path(), limit).unwrap_err();
        assert!(slow.to_string().contains("timed out"));
    }
}
