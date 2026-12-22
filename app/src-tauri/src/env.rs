//! Puts right the environment the daemon hands to the agents, when the app was
//! started from a desktop rather than from a shell.

use std::path::{Path, PathBuf};

/// The AppImage file this program runs from. The variables alone are not proof:
/// a terminal that is itself an AppImage sets them too.
pub fn appimage() -> Option<PathBuf> {
    let appdir = std::env::var_os("APPDIR")?;
    let inside = std::env::current_exe().is_ok_and(|exe| exe.starts_with(&appdir));
    std::env::var_os("APPIMAGE")
        .filter(|_| inside)
        .map(PathBuf::from)
}

/// Call before any thread exists.
pub fn prepare_daemon() {
    if appimage().is_some() {
        leave_appimage();
    }
    #[cfg(target_os = "macos")]
    if let Some(path) = login_shell_path() {
        // SAFETY: the daemon has a single thread at this point.
        unsafe { std::env::set_var("PATH", path) };
    }
}

/// The AppImage points libraries and tools at its own mount. Agents would pick
/// those up instead of the system's.
fn leave_appimage() {
    let Some(appdir) = std::env::var_os("APPDIR").map(PathBuf::from) else {
        return;
    };
    for (key, cleaned) in cleaned_vars(&appdir) {
        // SAFETY: the daemon has a single thread at this point.
        unsafe {
            match cleaned {
                Some(cleaned) => std::env::set_var(&key, cleaned),
                None => std::env::remove_var(&key),
            }
        }
    }
    for key in APPIMAGE_VARS {
        // SAFETY: as above.
        unsafe { std::env::remove_var(key) };
    }
}

const APPIMAGE_VARS: [&str; 4] = ["APPDIR", "APPIMAGE", "ARGV0", "OWD"];

/// The variables that mention the mount, each with its value without it
/// (`None`: nothing is left).
fn cleaned_vars(appdir: &Path) -> Vec<(String, Option<String>)> {
    std::env::vars()
        .filter_map(|(key, value)| {
            let cleaned = without(&value, appdir);
            (cleaned.as_deref() != Some(value.as_str())).then_some((key, cleaned))
        })
        .collect()
}

/// For a program the app starts (an editor, a web editor server): the same
/// clean-up, on the child alone, since the app itself needs its mount.
pub fn leave_appimage_for(command: &mut std::process::Command) {
    let Some(appdir) = std::env::var_os("APPDIR").map(PathBuf::from) else {
        return;
    };
    if appimage().is_none() {
        return;
    }
    for (key, cleaned) in cleaned_vars(&appdir) {
        match cleaned {
            Some(cleaned) => command.env(&key, cleaned),
            None => command.env_remove(&key),
        };
    }
    for key in APPIMAGE_VARS {
        command.env_remove(key);
    }
}

/// A `:` separated value without the entries under `dir`, or `None` when
/// nothing is left of it.
fn without(value: &str, dir: &Path) -> Option<String> {
    if !value.contains(&*dir.to_string_lossy()) {
        return Some(value.to_string());
    }
    let kept: Vec<_> = value
        .split(':')
        .filter(|entry| !entry.is_empty() && !Path::new(entry).starts_with(dir))
        .collect();
    (!kept.is_empty()).then(|| kept.join(":"))
}

/// Apps opened from the Finder get a bare `PATH`, without `claude`, `codex` or
/// anything installed with Homebrew.
#[cfg(target_os = "macos")]
fn login_shell_path() -> Option<String> {
    use std::process::{Command, Stdio};

    const MARK: &str = "__ORPHEUS_PATH__";
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let output = Command::new(shell)
            .args(["-ilc", &format!("printf '{MARK}%s{MARK}' \"$PATH\"")])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let _ = send.send(output);
    });
    // A slow or stuck shell profile must not keep the daemon from starting.
    let output = receive
        .recv_timeout(std::time::Duration::from_secs(5))
        .ok()?
        .ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let path = text.split(MARK).nth(1)?;
    (!path.is_empty()).then(|| path.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_only_the_entries_of_the_mount() {
        let dir = Path::new("/tmp/.mount_orph");
        let without = |value| without(value, dir);
        assert_eq!(
            without("/tmp/.mount_orph/usr/bin:/usr/bin").as_deref(),
            Some("/usr/bin")
        );
        assert_eq!(without("/tmp/.mount_orph/usr/lib/:"), None);
        assert_eq!(without("en_US.UTF-8").as_deref(), Some("en_US.UTF-8"));
        assert_eq!(
            without("/tmp/.mount_orphan/bin").as_deref(),
            Some("/tmp/.mount_orphan/bin")
        );
    }
}
