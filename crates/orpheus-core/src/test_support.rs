//! Helpers shared by the tests of this crate and of the CLI. Not part of the API.

use std::path::Path;

use crate::platform;

/// Writes `body`, a script for `sh` that starts with `#!`, so that running
/// `path` runs it. Windows has no executable bit: `launch_target` and
/// `platform::command` run such a file in Git Bash.
pub fn script(path: &Path, body: &str) {
    std::fs::write(path, body).unwrap();
    platform::make_executable(path).unwrap();
}

/// A path as `sh` reads it inside a script.
pub fn sh_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// A program that exits at once with success, to stand in for an agent.
pub fn true_program() -> String {
    #[cfg(windows)]
    {
        let shell = platform::shell_program();
        if let Some(root) = shell.ancestors().nth(2) {
            let program = root.join("usr").join("bin").join("true.exe");
            if program.is_file() {
                return program.to_string_lossy().into_owned();
            }
        }
    }
    "true".into()
}

/// The shell the tests give to `Programs`.
pub fn shell() -> String {
    platform::shell_program().to_string_lossy().into_owned()
}
