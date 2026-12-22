//! Bridge between the interface and the daemon. The commands are `async` so git
//! and disk don't freeze the window.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use orpheus_core::client::{Client, Terminal};
use serde_json::{Value, json};
use tauri::State;
use tauri::ipc::{Channel, InvokeResponseBody};

type Reply<T> = Result<T, String>;

pub struct Daemon {
    pub client: Client,
    /// The running daemon comes from another build and could not be restarted.
    pub outdated: bool,
    pub data_dir: PathBuf,
    /// Set before stopping the daemon on purpose, so it isn't started again.
    pub quitting: AtomicBool,
    terminals: Mutex<HashMap<u64, Terminal>>,
    next_terminal: AtomicU64,
}

impl Daemon {
    pub fn new(client: Client, outdated: bool, data_dir: PathBuf) -> Self {
        Daemon {
            client,
            outdated,
            data_dir,
            quitting: AtomicBool::new(false),
            terminals: Mutex::default(),
            next_terminal: AtomicU64::new(1),
        }
    }
}

fn text(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[tauri::command(async)]
pub fn rpc(daemon: State<Daemon>, method: String, params: Value) -> Reply<Value> {
    daemon.client.call(&method, params).map_err(text)
}

const MAX_ATTACHMENT: usize = 20 * 1024 * 1024;

/// Keeps a pasted image in a file, so its path can go into a prompt. It stays
/// out of the worktree, where it would show in the diff.
#[tauri::command(async)]
pub fn save_attachment(daemon: State<Daemon>, bytes: Vec<u8>, extension: String) -> Reply<String> {
    if !["png", "jpeg", "gif", "webp"].contains(&extension.as_str()) {
        return Err(format!("{extension} images are not supported"));
    }
    if bytes.len() > MAX_ATTACHMENT {
        return Err("the image is larger than 20 MB".into());
    }
    let dir = daemon.data_dir.join("attachments");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let file = dir.join(format!("{}.{extension}", uuid::Uuid::new_v4()));
    std::fs::write(&file, bytes).map_err(|e| e.to_string())?;
    Ok(file.to_string_lossy().into_owned())
}

/// Opens a web page in the user's browser.
#[tauri::command]
pub fn open_url(url: String) -> Reply<()> {
    if !url.starts_with("https://") {
        return Err("only https links can be opened".into());
    }
    // `start` would read the `&` of a query as a second command.
    #[cfg(windows)]
    let (opener, leading) = ("rundll32", Some("url.dll,FileProtocolHandler"));
    #[cfg(target_os = "macos")]
    let (opener, leading) = ("open", None::<&str>);
    #[cfg(not(any(windows, target_os = "macos")))]
    let (opener, leading) = ("xdg-open", None::<&str>);
    let mut child = orpheus_core::platform::command(opener)
        .args(leading)
        .arg(url)
        .spawn()
        .map_err(|e| format!("running {opener}: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[tauri::command]
pub fn daemon_outdated(daemon: State<Daemon>) -> bool {
    daemon.outdated
}

/// Windows without Git Bash, which project commands and shell agents need.
#[tauri::command]
pub fn git_bash_missing() -> bool {
    orpheus_core::platform::shell_missing()
}

#[tauri::command(async)]
pub fn pty_attach(
    daemon: State<Daemon>,
    id: String,
    output: Channel<InvokeResponseBody>,
) -> Reply<u64> {
    let terminal = daemon
        .client
        .attach(&id, move |data| {
            let _ = output.send(InvokeResponseBody::Raw(data));
        })
        .map_err(text)?;
    let handle = daemon.next_terminal.fetch_add(1, Ordering::Relaxed);
    daemon.terminals.lock().unwrap().insert(handle, terminal);
    Ok(handle)
}

#[tauri::command(async)]
pub fn pty_detach(daemon: State<Daemon>, terminal: u64) {
    daemon.terminals.lock().unwrap().remove(&terminal);
}

// Synchronous on purpose: keystrokes must arrive in the order they were sent.
#[tauri::command]
pub fn pty_input(daemon: State<Daemon>, id: String, data: String) -> Reply<()> {
    daemon
        .client
        .call("pty_input", json!({ "id": id, "data": data }))
        .map_err(text)?;
    Ok(())
}
