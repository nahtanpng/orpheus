//! Which of the programs Orpheus needs are on this machine.

use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::launch::Programs;
use crate::platform;

/// A program asking its version, or the login of `gh`, answers quickly or not at all.
const LIMIT: Duration = Duration::from_secs(4);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tool {
    /// What it is called in the interface: `git`, `claude`…
    pub name: String,
    /// Whether the system finds it.
    pub found: bool,
    /// The first line of `--version`, when it printed one.
    pub version: Option<String>,
    /// Only for `gh`: whether it is logged in to GitHub.
    pub signed_in: Option<bool>,
}

/// The programs Orpheus runs, looked for the way an agent would be started:
/// the path the user set in the settings, or else `PATH`.
pub fn check(programs: &Programs) -> Vec<Tool> {
    let wanted = [
        ("git", "git"),
        ("gh", programs.gh.as_str()),
        ("claude", programs.claude.as_str()),
        ("codex", programs.codex.as_str()),
        ("opencode", programs.opencode.as_str()),
    ];
    wanted
        .into_iter()
        .map(|(name, program)| {
            let path = platform::resolve_program(program);
            let version = path.as_deref().and_then(version_of);
            let signed_in = (name == "gh" && path.is_some()).then(|| {
                path.as_deref()
                    .is_some_and(|p| succeeds(p, &["auth", "status"]))
            });
            Tool {
                name: name.into(),
                found: path.is_some(),
                version,
                signed_in,
            }
        })
        .collect()
}

fn version_of(program: &Path) -> Option<String> {
    let out = crate::models::capture(
        &program.to_string_lossy(),
        &["--version"],
        "",
        &std::env::temp_dir(),
        LIMIT,
    )
    .ok()?;
    let line = out.lines().next()?.trim();
    (!line.is_empty()).then(|| line.chars().take(80).collect())
}

/// Whether the program runs `args` and exits with success within the limit.
fn succeeds(program: &Path, args: &[&str]) -> bool {
    let (target, leading) = platform::launch_target(&program.to_string_lossy());
    let spawned = platform::spawn_tree(
        std::process::Command::new(target)
            .args(leading)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    );
    let Ok((mut child, tree)) = spawned else {
        return false;
    };
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.success(),
            Ok(None) if started.elapsed() < LIMIT => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                tree.kill(&mut child);
                return false;
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::test_support::script;

    fn programs(dir: &Path) -> Programs {
        let ok = dir.join("claude");
        script(
            &ok,
            "#!/bin/sh\necho 'claude 9.9.9 (test)'\necho second line\n",
        );
        let gh = dir.join("gh");
        script(&gh, "#!/bin/sh\n[ \"$1\" = auth ] && exit 1\nexit 0\n");
        Programs {
            claude: ok.to_string_lossy().into_owned(),
            gh: gh.to_string_lossy().into_owned(),
            codex: dir.join("missing").to_string_lossy().into_owned(),
            ..Programs::default()
        }
    }

    #[test]
    fn it_tells_what_is_installed_and_what_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let tools = check(&programs(dir.path()));
        let get = |name: &str| tools.iter().find(|t| t.name == name).unwrap();
        assert!(get("claude").found);
        assert_eq!(
            get("claude").version.as_deref(),
            Some("claude 9.9.9 (test)")
        );
        assert!(!get("codex").found);
        assert_eq!(get("codex").version, None);
        assert_eq!(get("codex").signed_in, None);
    }

    #[test]
    fn gh_says_whether_it_is_signed_in() {
        let dir = tempfile::tempdir().unwrap();
        let tools = check(&programs(dir.path()));
        let gh = tools.iter().find(|t| t.name == "gh").unwrap();
        assert!(gh.found);
        // The script fails `auth status`.
        assert_eq!(gh.signed_in, Some(false));
    }
}
