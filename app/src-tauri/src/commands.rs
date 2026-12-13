//! Bridge between the interface and the daemon. The commands are `async` so git
//! and disk don't freeze the window.

use std::collections::HashMap;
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
    /// Set before stopping the daemon on purpose, so it isn't started again.
    pub quitting: AtomicBool,
    terminals: Mutex<HashMap<u64, Terminal>>,
    next_terminal: AtomicU64,
}

impl Daemon {
    pub fn new(client: Client, outdated: bool) -> Self {
        Daemon {
            client,
            outdated,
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

/// Opens a web page in the user's browser.
#[tauri::command]
pub fn open_url(url: String) -> Reply<()> {
    if !url.starts_with("https://") {
        return Err("only https links can be opened".into());
    }
    let mut child = std::process::Command::new("xdg-open")
        .arg(url)
        .spawn()
        .map_err(|e| format!("running xdg-open: {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[tauri::command]
pub fn daemon_outdated(daemon: State<Daemon>) -> bool {
    daemon.outdated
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
