//! What differs between Unix and Windows, in one place. The rest of the crate
//! calls these and carries no `cfg` of its own.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

#[cfg(unix)]
pub use std::os::unix::net::{UnixListener as LocalListener, UnixStream as LocalStream};
#[cfg(windows)]
pub use uds_windows::{UnixListener as LocalListener, UnixStream as LocalStream};

#[cfg(windows)]
pub const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
#[cfg(windows)]
pub const DETACHED_PROCESS: u32 = 0x0000_0008;
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A `Command` that does not flash a console window when the app has none. On
/// Windows the program is looked up with `PATHEXT` first, as a shell would.
pub fn command(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let (target, leading) = match program.as_ref().to_str() {
            Some(name) => launch_target(name),
            None => (program.as_ref().to_string_lossy().into_owned(), Vec::new()),
        };
        let mut command = Command::new(target);
        command.args(leading).creation_flags(CREATE_NO_WINDOW);
        command
    }
    #[cfg(not(windows))]
    Command::new(program)
}

/// The user's home folder: `USERPROFILE` on Windows, `HOME` elsewhere.
pub fn home_dir() -> Option<PathBuf> {
    let primary = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    [primary, "HOME"]
        .into_iter()
        .filter_map(std::env::var_os)
        .find(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Where the daemon keeps its socket, lock and database by default.
pub fn default_data_dir(home: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(dir) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir).join("orpheus");
    }
    home.join(".local/share/orpheus")
}

/// The path without the `\\?\` prefix Windows adds when resolving it, which git
/// and `cmd` do not understand.
pub fn canonical(path: &Path) -> io::Result<PathBuf> {
    dunce::canonicalize(path)
}

/// Paths as git prints them (`C:/Users/x`) in the form the rest of the system uses.
pub fn native_path(path: &str) -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(path.replace('/', "\\"))
    }
    #[cfg(not(windows))]
    {
        PathBuf::from(path)
    }
}

/// Only the owner may use the file or folder. Windows keeps the user's profile
/// private already.
pub fn restrict_permissions(path: &Path, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
    }
    #[cfg(not(unix))]
    {
        let _ = (path, mode);
        Ok(())
    }
}

pub fn make_executable(path: &Path) -> io::Result<()> {
    restrict_permissions(path, 0o755)
}

/// The shell that runs project commands: `sh`, or Git Bash on Windows, where
/// `ORPHEUS_SHELL` overrides it.
pub fn shell_program() -> PathBuf {
    #[cfg(windows)]
    {
        git_bash()
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("sh")
    }
}

#[cfg(windows)]
fn git_bash() -> PathBuf {
    if let Some(shell) = std::env::var_os("ORPHEUS_SHELL").filter(|v| !v.is_empty()) {
        return PathBuf::from(shell);
    }
    // `<git>\cmd\git.exe` sits next to `<git>\bin\bash.exe`. WSL's bash in
    // System32 is not a substitute: it runs another system.
    if let Some(git) = resolve_program("git") {
        let root = git.ancestors().nth(2);
        for relative in ["bin\\bash.exe", "usr\\bin\\bash.exe"] {
            if let Some(bash) = root.map(|r| r.join(relative)).filter(|b| b.is_file()) {
                return bash;
            }
        }
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
        if let Some(base) = std::env::var_os(var) {
            let bash = PathBuf::from(base).join("Git\\bin\\bash.exe");
            if bash.is_file() {
                return bash;
            }
        }
    }
    PathBuf::from("C:\\Program Files\\Git\\bin\\bash.exe")
}

/// Windows without Git Bash: project commands and shell agents cannot run.
/// Elsewhere `sh` is always there.
pub fn shell_missing() -> bool {
    cfg!(windows) && !shell_program().is_file()
}

/// The file `name` runs, looking in `PATH` the way the system does. On Windows
/// that means `PATHEXT`, so `claude` finds npm's `claude.cmd`.
pub fn resolve_program(name: &str) -> Option<PathBuf> {
    let given = Path::new(name);
    if given.is_absolute() || given.components().count() > 1 {
        return find_file(given);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).find_map(|dir| find_file(&dir.join(name)))
}

#[cfg(unix)]
fn find_file(path: &Path) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let meta = std::fs::metadata(path).ok()?;
    (meta.is_file() && meta.permissions().mode() & 0o111 != 0).then(|| path.to_path_buf())
}

#[cfg(windows)]
fn find_file(path: &Path) -> Option<PathBuf> {
    const RUNNABLE: [&str; 4] = ["exe", "com", "bat", "cmd"];
    let has_runnable_extension = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| RUNNABLE.iter().any(|r| e.eq_ignore_ascii_case(r)));
    if has_runnable_extension && path.is_file() {
        return Some(path.to_path_buf());
    }
    // An extensionless file next to `claude.cmd` is a script for sh; it is not
    // what CreateProcess can run.
    RUNNABLE.iter().find_map(|ext| {
        let mut name = path.as_os_str().to_owned();
        name.push(".");
        name.push(ext);
        let candidate = PathBuf::from(name);
        candidate.is_file().then_some(candidate)
    })
}

/// What to run, and with which leading arguments, to start `program` so its
/// arguments arrive as given. npm installs agents as `.cmd` files, and those
/// pass through cmd.exe, which would mangle the quotes and `&` in a prompt:
/// the shim is read and the script it starts is run directly.
pub fn launch_target(program: &str) -> (String, Vec<String>) {
    #[cfg(windows)]
    if let Some(found) = resolve_program(program) {
        let batch = found
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("cmd") || e.eq_ignore_ascii_case("bat"));
        if batch && let Some(target) = read_npm_shim(&found) {
            return target;
        }
        return (found.to_string_lossy().into_owned(), Vec::new());
    }
    // A script that starts with `#!` is what Unix would run: Git Bash does it here.
    #[cfg(windows)]
    if is_script(Path::new(program)) {
        return (
            shell_program().to_string_lossy().into_owned(),
            vec![program.to_string()],
        );
    }
    (program.to_string(), Vec::new())
}

#[cfg(windows)]
fn is_script(path: &Path) -> bool {
    use std::io::Read;
    let mut start = [0u8; 2];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut start))
        .is_ok_and(|_| &start == b"#!")
}

/// The program an npm `.cmd` shim starts: `node script.js` or a native `.exe`.
#[cfg(windows)]
fn read_npm_shim(shim: &Path) -> Option<(String, Vec<String>)> {
    let text = std::fs::read_to_string(shim).ok()?;
    let dir = shim.parent()?;
    let mut script = None;
    let mut native = None;
    for marker in ["%dp0%", "%~dp0"] {
        for piece in text.split(marker).skip(1) {
            let Some(end) = piece.find('"') else { continue };
            let relative = piece[..end].trim_start_matches(['\\', '/']);
            if relative.is_empty() || relative.contains('%') {
                continue;
            }
            let lower = relative.to_ascii_lowercase();
            if lower.ends_with(".js") || lower.ends_with(".cjs") || lower.ends_with(".mjs") {
                script = Some(dir.join(relative));
            } else if lower.ends_with(".exe") && lower != "node.exe" {
                native = Some(dir.join(relative));
            }
        }
    }
    if let Some(exe) = native.filter(|p| p.is_file()) {
        return Some((exe.to_string_lossy().into_owned(), Vec::new()));
    }
    let script = script.filter(|p| p.is_file())?;
    let node = Some(dir.join("node.exe"))
        .filter(|p| p.is_file())
        .or_else(|| resolve_program("node"))?;
    Some((
        node.to_string_lossy().into_owned(),
        vec![script.to_string_lossy().into_owned()],
    ))
}

/// Waits until nothing holds `dir` open. Windows keeps the folder of a process
/// that was just killed locked for a moment, and git would delete the files
/// and then fail on the folder, leaving the worktree half removed. Renaming a
/// folder fails while it is in use, so a rename there and back tells.
pub fn wait_until_free(dir: &Path) {
    #[cfg(windows)]
    {
        let Some(name) = dir.file_name() else { return };
        let probe = dir.with_file_name(format!("{}.orpheus-probe", name.to_string_lossy()));
        for _ in 0..50 {
            if std::fs::rename(dir, &probe).is_ok() {
                // Nothing else could have taken it in this instant.
                let _ = std::fs::rename(&probe, dir);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    #[cfg(not(windows))]
    let _ = dir;
}

/// Links `to` to `from`. Windows may refuse a symlink without Developer Mode:
/// a folder then gets a junction and a file gets a copy.
pub fn link(from: &Path, to: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(from, to)
    }
    #[cfg(windows)]
    {
        if from.is_dir() {
            std::os::windows::fs::symlink_dir(from, to).or_else(|_| junction::create(from, to))
        } else {
            std::os::windows::fs::symlink_file(from, to)
                .or_else(|_| std::fs::copy(from, to).map(|_| ()))
        }
    }
}

/// Takes down a process and everything it started.
pub struct Tree {
    #[cfg(unix)]
    group: u32,
    #[cfg(windows)]
    job: Option<Job>,
}

impl Tree {
    /// Asks the process and what it started to stop, and returns whether it
    /// did: Windows has no polite signal, so there only `kill` ends them.
    pub fn terminate(&self) -> bool {
        #[cfg(unix)]
        {
            // SAFETY: the child leads its own group and has not been reaped.
            unsafe { libc::killpg(self.group as libc::pid_t, libc::SIGTERM) };
            true
        }
        #[cfg(windows)]
        false
    }

    /// Call before `wait`: a reaped process may have had its id reused.
    pub fn kill(&self, child: &mut Child) {
        #[cfg(unix)]
        {
            let _ = child;
            // SAFETY: the child leads its own group and has not been reaped.
            unsafe { libc::killpg(self.group as libc::pid_t, libc::SIGKILL) };
        }
        #[cfg(windows)]
        match &self.job {
            Some(job) => job.kill(),
            None => {
                let _ = child.kill();
            }
        }
    }
}

/// Starts `command` as the head of a tree that `Tree::kill` can end.
pub fn spawn_tree(command: &mut Command) -> io::Result<(Child, Tree)> {
    spawn_in_tree(command, false)
}

/// Like `spawn_tree`, but on Windows the tree ends with the process that
/// started it, even if that one is killed: a server must not outlive the app.
pub fn spawn_tree_bound(command: &mut Command) -> io::Result<(Child, Tree)> {
    spawn_in_tree(command, true)
}

fn spawn_in_tree(command: &mut Command, bound: bool) -> io::Result<(Child, Tree)> {
    #[cfg(unix)]
    let _ = bound;
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let child = command.process_group(0).spawn()?;
        let tree = Tree { group: child.id() };
        Ok((child, tree))
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        use std::os::windows::process::CommandExt;
        let child = command
            .creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW)
            .spawn()?;
        let job = Job::new()
            .ok()
            .filter(|j| !bound || j.kill_on_close().is_ok())
            .filter(|j| j.assign(child.as_raw_handle()).is_ok());
        Ok((child, Tree { job }))
    }
}

#[cfg(windows)]
pub use job::Job;

#[cfg(windows)]
mod job {
    use std::io;
    use std::os::windows::io::RawHandle;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject, TerminateJobObject,
    };

    /// A Windows job object: the way to end a process together with its children.
    pub struct Job(HANDLE);

    // SAFETY: a job handle may be used from any thread.
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn new() -> io::Result<Job> {
            // SAFETY: no attributes and no name.
            let handle = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(Job(handle))
        }

        pub fn assign(&self, process: RawHandle) -> io::Result<()> {
            // SAFETY: both handles are open for the duration of the call.
            if unsafe { AssignProcessToJobObject(self.0, process as HANDLE) } == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        /// The processes of the job end when the last handle to it closes,
        /// which the system also does when the owner dies.
        pub fn kill_on_close(&self) -> io::Result<()> {
            // SAFETY: the struct is plain data, all zeroes is a valid value.
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { std::mem::zeroed() };
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            // SAFETY: `info` is as large as the size passed with it.
            let done = unsafe {
                SetInformationJobObject(
                    self.0,
                    JobObjectExtendedLimitInformation,
                    (&raw const info).cast(),
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                )
            };
            if done == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        }

        pub fn kill(&self) {
            // SAFETY: the handle is open.
            unsafe { TerminateJobObject(self.0, 1) };
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            // SAFETY: the handle is ours and closed once.
            unsafe { CloseHandle(self.0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_program_on_the_path() {
        let name = if cfg!(windows) { "cmd" } else { "sh" };
        assert!(resolve_program(name).is_some());
        assert!(resolve_program("orpheus-no-such-program").is_none());
    }

    #[test]
    fn the_shell_is_there_where_the_tests_run() {
        // The Windows runners ship Git for Windows, and Unix has `sh`.
        assert!(!shell_missing());
    }

    #[test]
    fn killing_a_tree_ends_what_it_started() {
        let started = std::time::Instant::now();
        let mut command = if cfg!(windows) {
            let mut c = command("cmd");
            c.args(["/c", "ping -n 30 127.0.0.1 > nul"]);
            c
        } else {
            let mut c = command("sh");
            c.args(["-c", "sleep 30 & wait"]);
            c
        };
        let (mut child, tree) = spawn_tree(&mut command).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        tree.kill(&mut child);
        child.wait().unwrap();
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn native_path_matches_the_system() {
        let path = native_path("a/b");
        assert_eq!(path.components().count(), 2);
    }
}
