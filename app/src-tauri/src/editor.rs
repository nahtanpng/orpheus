//! Editing a task's files by hand: opening the user's own editor on the task's
//! folder, and a web editor (code-server) that runs here and shows inside the app.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use orpheus_core::platform::{self, Tree};
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, State};

use crate::commands::Daemon;
use crate::env;

type Reply<T> = Result<T, String>;

/// The web editor that is downloaded, with what is checked about each file.
const VERSION: &str = "4.150.0";
/// Servers kept running at once; opening another stops the one used longest ago.
const MAX_SERVERS: usize = 3;
const STARTUP: Duration = Duration::from_secs(20);

struct Asset {
    platform: &'static str,
    size: u64,
    sha256: &'static str,
}

fn asset(os: &str, arch: &str) -> Option<Asset> {
    let (platform, size, sha256) = match (os, arch) {
        ("linux", "x86_64") => (
            "linux-amd64",
            221_715_895,
            "d3f85e164e984c41c763fe15583a3c12644849fa353f10a04c48e96a5a4ff210",
        ),
        ("linux", "aarch64") => (
            "linux-arm64",
            222_272_606,
            "be3c30e6e4269081324c52347035f1cb50a9f2f7ff22ede7fe5a20a9a8894b59",
        ),
        ("macos", "x86_64") => (
            "macos-amd64",
            227_774_585,
            "ffd5e99fd5a053b371c9307b1b93de45bfade8bc23d838400c6748af79a5f598",
        ),
        ("macos", "aarch64") => (
            "macos-arm64",
            213_408_771,
            "5c2c2183b4d4f4e797d8335c5a3b530c1a0e7115aefaa8c8898240249ea792ac",
        ),
        _ => return None,
    };
    Some(Asset {
        platform,
        size,
        sha256,
    })
}

fn this_asset() -> Option<Asset> {
    asset(std::env::consts::OS, std::env::consts::ARCH)
}

/// `code-server-4.150.0-linux-amd64`: the file without `.tar.gz`, and the
/// folder inside it.
fn release_name(asset: &Asset) -> String {
    format!("code-server-{VERSION}-{}", asset.platform)
}

fn editor_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("editor")
}

fn installed_binary(data_dir: &Path) -> Option<PathBuf> {
    let binary = editor_dir(data_dir)
        .join(release_name(&this_asset()?))
        .join("bin/code-server");
    binary.is_file().then_some(binary)
}

/// The server to run: the one the user chose, or the one that was downloaded.
fn server_binary(data_dir: &Path, custom: Option<&str>) -> Option<PathBuf> {
    match custom {
        Some(path) => Some(PathBuf::from(path)).filter(|p| p.is_file()),
        None => installed_binary(data_dir),
    }
}

/// `open_command` and `server_path` of the settings.
fn editor_settings(daemon: &Daemon) -> (Option<String>, Option<String>) {
    let settings = daemon
        .client
        .call("get_settings", Value::Null)
        .unwrap_or(Value::Null);
    let get = |key: &str| settings["editor"][key].as_str().map(String::from);
    (get("open_command"), get("server_path"))
}

fn cwd_of(daemon: &Daemon, agent: &str) -> Reply<String> {
    let agents = daemon
        .client
        .call("list_agents", Value::Null)
        .map_err(|e| format!("{e:#}"))?;
    let cwd = agents
        .as_array()
        .and_then(|all| all.iter().find(|a| a["id"] == agent))
        .and_then(|a| a["cwd"].as_str())
        .ok_or("that task no longer exists")?;
    if !Path::new(cwd).is_dir() {
        return Err(format!("the folder {cwd} no longer exists"));
    }
    Ok(cwd.to_string())
}

// ---- The user's own editor ------------------------------------------------

#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct Found {
    id: &'static str,
    label: &'static str,
    /// The program, with its full path.
    command: String,
}

/// (id, name, programs, where macOS keeps the program of the app).
const EDITORS: &[(&str, &str, &[&str], &str)] = &[
    (
        "zed",
        "Zed",
        &["zed", "zeditor"],
        "/Applications/Zed.app/Contents/MacOS/cli",
    ),
    (
        "code",
        "VS Code",
        &["code"],
        "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
    ),
    (
        "cursor",
        "Cursor",
        &["cursor"],
        "/Applications/Cursor.app/Contents/Resources/app/bin/cursor",
    ),
    (
        "codium",
        "VSCodium",
        &["codium"],
        "/Applications/VSCodium.app/Contents/Resources/app/bin/codium",
    ),
    (
        "subl",
        "Sublime Text",
        &["subl"],
        "/Applications/Sublime Text.app/Contents/SharedSupport/bin/subl",
    ),
];

/// A program started from the desktop does not get the `PATH` of a shell.
fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    if let Some(home) = platform::home_dir() {
        dirs.push(home.join(".local/bin"));
    }
    #[cfg(windows)]
    {
        // Where the editors put their command when they are installed for one user.
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let local = local.into_iter().flat_map(|base| {
            [
                "Programs\\Microsoft VS Code\\bin",
                "Programs\\cursor\\resources\\app\\bin",
                "Programs\\VSCodium\\bin",
                "Programs\\Zed\\bin",
            ]
            .map(|relative| base.join(relative))
        });
        let system = ["ProgramFiles", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(std::env::var_os)
            .flat_map(|base| {
                let base = PathBuf::from(base);
                [
                    base.join("Microsoft VS Code\\bin"),
                    base.join("Sublime Text"),
                ]
            });
        dirs.extend(local.chain(system));
    }
    #[cfg(not(windows))]
    for extra in ["/usr/local/bin", "/opt/homebrew/bin", "/snap/bin"] {
        dirs.push(extra.into());
    }
    dirs
}

/// The file `program` runs in `dir`. On Windows an editor is `code.cmd` or
/// `zed.exe`, and the extensionless file next to a `.cmd` is a script for sh.
fn find_in(dirs: &[PathBuf], program: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        dirs.iter()
            .find_map(|d| platform::resolve_program(&d.join(program).to_string_lossy()))
    }
    #[cfg(not(windows))]
    {
        dirs.iter().map(|d| d.join(program)).find(|p| p.is_file())
    }
}

fn find_editors(dirs: &[PathBuf]) -> Vec<Found> {
    EDITORS
        .iter()
        .filter_map(|(id, label, programs, app)| {
            let path = programs.iter().find_map(|p| find_in(dirs, p)).or_else(|| {
                Some(PathBuf::from(app)).filter(|p| cfg!(target_os = "macos") && p.is_file())
            })?;
            Some(Found {
                id,
                label,
                command: path.to_string_lossy().into_owned(),
            })
        })
        .collect()
}

/// The words of a command line. Quotes keep a path with spaces together.
fn words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started || !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, c) => word.push(c),
        }
    }
    if started || !word.is_empty() {
        words.push(word);
    }
    words
}

/// What to run: what was asked for (only something the user set or something
/// found: the page cannot run just anything), else the setting, else the
/// first editor found.
fn pick(configured: Option<&str>, requested: Option<&str>, found: &[Found]) -> Reply<Vec<String>> {
    let line = match requested {
        Some(r) if Some(r) == configured || found.iter().any(|f| f.command == r) => r.to_string(),
        Some(_) => return Err("that is not one of the editors found".into()),
        None => match (configured, found.first()) {
            (Some(c), _) => c.to_string(),
            (None, Some(f)) => f.command.clone(),
            (None, None) => {
                return Err("no editor was found; set the command in Settings, Editor".into());
            }
        },
    };
    let words = words(&line);
    if words.is_empty() {
        return Err("the editor command is empty".into());
    }
    Ok(words)
}

#[tauri::command(async)]
pub fn detect_editors() -> Vec<Found> {
    find_editors(&search_dirs())
}

/// Opens the task's folder in the user's editor.
#[tauri::command(async)]
pub fn open_in_editor(daemon: State<Daemon>, agent: String, command: Option<String>) -> Reply<()> {
    let cwd = cwd_of(&daemon, &agent)?;
    let (configured, _) = editor_settings(&daemon);
    let words = pick(
        configured.as_deref(),
        command.as_deref(),
        &find_editors(&search_dirs()),
    )?;
    let mut run = platform::command(&words[0]);
    run.args(&words[1..])
        .arg(&cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    env::leave_appimage_for(&mut run);
    let mut child = run
        .spawn()
        .map_err(|e| format!("running {}: {e}", words[0]))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

// ---- The web editor -------------------------------------------------------

struct Server {
    child: Child,
    /// The server and everything it starts.
    tree: Tree,
    url: String,
    used: Instant,
}

pub struct Editors {
    dir: PathBuf,
    servers: Mutex<HashMap<String, Server>>,
    /// One server starts at a time, so a task is never started twice.
    starting: Mutex<()>,
    installing: AtomicBool,
}

impl Editors {
    pub fn new(data_dir: &Path) -> Self {
        Editors {
            dir: editor_dir(data_dir),
            servers: Mutex::default(),
            starting: Mutex::default(),
            installing: AtomicBool::new(false),
        }
    }

    /// For when the app closes.
    pub fn stop_all(&self) {
        let all: Vec<(Child, Tree)> = self
            .servers
            .lock()
            .unwrap()
            .drain()
            .map(|(_, s)| (s.child, s.tree))
            .collect();
        terminate(all);
        let _ = std::fs::remove_file(self.pids());
    }

    fn pids(&self) -> PathBuf {
        self.dir.join("servers.pids")
    }

    /// Kept on disk, so that servers left by a crash are found at the next start.
    fn remember(&self, servers: &HashMap<String, Server>) {
        let pids: Vec<String> = servers.values().map(|s| s.child.id().to_string()).collect();
        let _ = std::fs::write(self.pids(), pids.join("\n"));
    }

    /// Stops the servers a previous run left behind. On Windows there are none:
    /// they run in a job that ends with the app.
    pub fn reap(&self) {
        #[cfg(unix)]
        if let Ok(pids) = std::fs::read_to_string(self.pids()) {
            for pid in pids.lines().filter_map(|l| l.trim().parse::<i32>().ok()) {
                let command = Command::new("ps")
                    .args(["-p", &pid.to_string(), "-o", "command="])
                    .output()
                    .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
                    .unwrap_or_default();
                // The number may belong to something else by now.
                if command.contains("code-server") {
                    // SAFETY: `kill` takes numbers only; the group was made by `setsid`.
                    unsafe { libc::kill(-pid, libc::SIGTERM) };
                }
            }
        }
        let _ = std::fs::remove_file(self.pids());
    }
}

/// Asks the servers to stop, and ends the ones still there after a moment.
fn terminate(mut servers: Vec<(Child, Tree)>) {
    let polite: Vec<bool> = servers.iter().map(|(_, tree)| tree.terminate()).collect();
    if polite.contains(&true) {
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline
            && servers
                .iter_mut()
                .any(|(c, _)| c.try_wait().ok().flatten().is_none())
        {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    for (child, tree) in &mut servers {
        if child.try_wait().ok().flatten().is_none() {
            tree.kill(child);
        }
        let _ = child.wait();
    }
}

#[derive(Serialize)]
pub struct Status {
    /// There is a server to run.
    installed: bool,
    /// It is the one the user chose in the settings.
    custom: bool,
    version: &'static str,
    /// The download is for this system.
    supported: bool,
    size: u64,
    installing: bool,
    /// Tasks with a server running.
    running: Vec<String>,
}

#[tauri::command(async)]
pub fn editor_status(daemon: State<Daemon>, editors: State<Editors>) -> Status {
    let (_, custom) = editor_settings(&daemon);
    let asset = this_asset();
    let mut servers = editors.servers.lock().unwrap();
    servers.retain(|_, s| s.child.try_wait().ok().flatten().is_none());
    Status {
        installed: server_binary(&daemon.data_dir, custom.as_deref()).is_some(),
        custom: custom.is_some(),
        version: VERSION,
        supported: asset.is_some(),
        size: asset.map_or(0, |a| a.size),
        installing: editors.installing.load(Ordering::SeqCst),
        running: servers.keys().cloned().collect(),
    }
}

fn progress(app: &AppHandle, phase: &str, done: u64, total: u64) {
    let _ = app.emit(
        "editor://progress",
        json!({ "phase": phase, "done": done, "total": total }),
    );
}

fn sha256_of(file: &Path) -> Reply<String> {
    let mut sum = if cfg!(target_os = "macos") {
        let mut c = Command::new("shasum");
        c.args(["-a", "256"]);
        c
    } else {
        Command::new("sha256sum")
    };
    let out = sum
        .arg(file)
        .output()
        .map_err(|e| format!("checking the download: {e}"))?;
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .map(str::to_lowercase)
        .ok_or_else(|| "could not check the download".to_string())
}

fn download(app: &AppHandle, asset: &Asset, file: &Path) -> Reply<()> {
    let name = release_name(asset);
    let url =
        format!("https://github.com/coder/code-server/releases/download/v{VERSION}/{name}.tar.gz");
    let mut curl = Command::new("curl")
        .args(["-fL", "-sS", "--retry", "3", "-o"])
        .arg(file)
        .arg(&url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("running curl: {e}"))?;
    let status = loop {
        if let Some(status) = curl.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        let done = std::fs::metadata(file).map_or(0, |m| m.len());
        progress(app, "download", done, asset.size);
        std::thread::sleep(Duration::from_millis(250));
    };
    if !status.success() {
        let mut error = String::new();
        if let Some(mut stderr) = curl.stderr.take() {
            let _ = stderr.read_to_string(&mut error);
        }
        return Err(format!("the download failed: {}", error.trim()));
    }
    Ok(())
}

fn do_install(app: &AppHandle, data_dir: &Path) -> Reply<()> {
    let asset = this_asset().ok_or("there is no web editor for this system")?;
    let name = release_name(&asset);
    let dir = editor_dir(data_dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join("download.tar.gz");
    let unpacked = dir.join(".unpacking");
    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_dir_all(&unpacked);

    let result = (|| {
        download(app, &asset, &file)?;
        progress(app, "verify", asset.size, asset.size);
        if sha256_of(&file)? != asset.sha256 {
            return Err("the download is not the file that was expected".to_string());
        }
        progress(app, "extract", asset.size, asset.size);
        std::fs::create_dir_all(&unpacked).map_err(|e| e.to_string())?;
        let tar = Command::new("tar")
            .arg("-xzf")
            .arg(&file)
            .arg("-C")
            .arg(&unpacked)
            .output()
            .map_err(|e| format!("running tar: {e}"))?;
        if !tar.status.success() {
            return Err(format!(
                "unpacking failed: {}",
                String::from_utf8_lossy(&tar.stderr).trim()
            ));
        }
        let target = dir.join(&name);
        let _ = std::fs::remove_dir_all(&target);
        std::fs::rename(unpacked.join(&name), &target).map_err(|e| format!("installing: {e}"))
    })();
    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_dir_all(&unpacked);
    result?;

    // Older versions are no longer needed.
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let other = entry.file_name().to_string_lossy().into_owned();
        if other.starts_with("code-server-") && other != name {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
    Ok(())
}

#[tauri::command(async)]
pub fn editor_install(app: AppHandle, daemon: State<Daemon>, editors: State<Editors>) -> Reply<()> {
    if editors.installing.swap(true, Ordering::SeqCst) {
        return Err("the editor is already being downloaded".into());
    }
    let result = do_install(&app, &daemon.data_dir);
    editors.installing.store(false, Ordering::SeqCst);
    result
}

/// Removes the download. Settings and extensions stay.
#[tauri::command(async)]
pub fn editor_uninstall(daemon: State<Daemon>, editors: State<Editors>) -> Reply<()> {
    editors.stop_all();
    let dir = editor_dir(&daemon.data_dir);
    for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with("code-server-")
        {
            std::fs::remove_dir_all(entry.path()).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// `/a b` as `/a%20b`: the folder goes in the address.
fn encode(path: &str) -> String {
    let mut out = String::new();
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn free_port() -> Reply<u16> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|e| e.to_string())?;
    listener
        .local_addr()
        .map(|a| a.port())
        .map_err(|e| e.to_string())
}

fn healthy(port: u16) -> bool {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(300)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
    let request = "GET /healthz HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n";
    let mut reply = [0u8; 12];
    stream.write_all(request.as_bytes()).is_ok()
        && stream.read_exact(&mut reply).is_ok()
        && reply.starts_with(b"HTTP/1.1 200")
}

fn tail(file: &Path) -> String {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let lines: Vec<&str> = text.lines().rev().take(5).collect();
    lines.into_iter().rev().collect::<Vec<_>>().join("\n")
}

/// Starts the server for a task, or returns the address of the one running.
#[tauri::command(async)]
pub fn editor_start(
    daemon: State<Daemon>,
    editors: State<Editors>,
    agent: String,
) -> Reply<String> {
    let _one_at_a_time = editors.starting.lock().unwrap();
    {
        let mut servers = editors.servers.lock().unwrap();
        if let Some(server) = servers.get_mut(&agent) {
            if server.child.try_wait().ok().flatten().is_none() {
                server.used = Instant::now();
                return Ok(server.url.clone());
            }
            servers.remove(&agent);
        }
    }
    let cwd = cwd_of(&daemon, &agent)?;
    let (_, custom) = editor_settings(&daemon);
    let binary = server_binary(&daemon.data_dir, custom.as_deref())
        .ok_or("the web editor is not installed; download it in Settings, Editor")?;
    let dir = &editors.dir;
    for sub in ["user", "extensions"] {
        std::fs::create_dir_all(dir.join(sub)).map_err(|e| e.to_string())?;
    }
    let port = free_port()?;
    let log_file = dir.join("server.log");
    let log = std::fs::File::options()
        .create(true)
        .append(true)
        .open(&log_file)
        .map_err(|e| e.to_string())?;
    let mut run = Command::new(&binary);
    run.args(["--bind-addr", &format!("127.0.0.1:{port}")])
        .args(["--auth", "none"])
        .args([
            "--disable-telemetry",
            "--disable-update-check",
            "--disable-workspace-trust",
        ])
        .arg("--user-data-dir")
        .arg(dir.join("user"))
        .arg("--extensions-dir")
        .arg(dir.join("extensions"))
        .arg(&cwd)
        .stdin(Stdio::null())
        .stdout(log.try_clone().map_err(|e| e.to_string())?)
        .stderr(log);
    env::leave_appimage_for(&mut run);
    // A group of its own, to stop it with everything it starts.
    let (mut child, tree) = platform::spawn_tree_bound(&mut run)
        .map_err(|e| format!("running {}: {e}", binary.display()))?;

    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Err(format!(
                "the editor stopped ({status}):\n{}",
                tail(&log_file)
            ));
        }
        if healthy(port) {
            break;
        }
        if start.elapsed() > STARTUP {
            terminate(vec![(child, tree)]);
            return Err(format!("the editor did not start:\n{}", tail(&log_file)));
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    let url = format!("http://127.0.0.1:{port}/?folder={}", encode(&cwd));
    let mut servers = editors.servers.lock().unwrap();
    let mut stopped = Vec::new();
    while servers.len() >= MAX_SERVERS {
        let Some(oldest) = servers
            .iter()
            .min_by_key(|(_, s)| s.used)
            .map(|(id, _)| id.clone())
        else {
            break;
        };
        stopped.extend(servers.remove(&oldest).map(|s| (s.child, s.tree)));
    }
    servers.insert(
        agent,
        Server {
            child,
            tree,
            url: url.clone(),
            used: Instant::now(),
        },
    );
    editors.remember(&servers);
    drop(servers);
    terminate(stopped);
    Ok(url)
}

#[tauri::command(async)]
pub fn editor_stop(editors: State<Editors>, agent: String) {
    let mut servers = editors.servers.lock().unwrap();
    let server = servers.remove(&agent);
    editors.remember(&servers);
    drop(servers);
    terminate(server.into_iter().map(|s| (s.child, s.tree)).collect());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(command: &str) -> Found {
        Found {
            id: "zed",
            label: "Zed",
            command: command.into(),
        }
    }

    #[test]
    fn every_supported_system_has_a_checked_download() {
        for (os, arch) in [
            ("linux", "x86_64"),
            ("linux", "aarch64"),
            ("macos", "x86_64"),
            ("macos", "aarch64"),
        ] {
            let asset = asset(os, arch).unwrap();
            assert_eq!(asset.sha256.len(), 64);
            assert!(asset.size > 100_000_000);
        }
        assert!(asset("windows", "x86_64").is_none());
    }

    #[test]
    fn folders_go_in_the_address_encoded() {
        assert_eq!(encode("/home/a b/c-d_e.f"), "/home/a%20b/c-d_e.f");
        assert_eq!(encode("/tmp/ç?#"), "/tmp/%C3%A7%3F%23");
    }

    #[test]
    fn quotes_keep_a_path_with_spaces_in_one_word() {
        assert_eq!(words("code -n"), ["code", "-n"]);
        assert_eq!(
            words(r#""/Applications/Sublime Text/subl" -n"#),
            ["/Applications/Sublime Text/subl", "-n"]
        );
        assert_eq!(words("  zed   "), ["zed"]);
        assert!(words("   ").is_empty());
    }

    #[test]
    fn the_setting_comes_before_what_was_found() {
        let list = [found("/usr/bin/zed")];
        assert_eq!(pick(Some("code -n"), None, &list).unwrap(), ["code", "-n"]);
        assert_eq!(pick(None, None, &list).unwrap(), ["/usr/bin/zed"]);
        assert!(pick(None, None, &[]).is_err());
    }

    #[test]
    fn only_a_known_editor_can_be_asked_for() {
        let list = [found("/usr/bin/zed")];
        assert!(pick(None, Some("/usr/bin/zed"), &list).is_ok());
        assert!(pick(Some("code"), Some("code"), &[]).is_ok());
        assert!(pick(None, Some("rm -rf /"), &list).is_err());
    }

    #[test]
    fn editors_are_found_in_the_given_folders() {
        let dir = tempfile::tempdir().unwrap();
        assert!(
            find_editors(&[dir.path().into()])
                .iter()
                .all(|f| f.id != "code")
        );
        let name = if cfg!(windows) { "code.cmd" } else { "code" };
        std::fs::write(dir.path().join(name), "").unwrap();
        let editors = find_editors(&[dir.path().into()]);
        assert!(
            editors
                .iter()
                .any(|f| f.id == "code" && f.command.ends_with(name))
        );
    }
}
