//! The process that owns the `Hub`, so agents survive the window being closed.
//!
//! One Unix socket, one request per connection: a JSON line `{method, params}`
//! answered by `{result}` or `{error}`. Two methods keep the connection open:
//! `subscribe` then streams `HubEvent`s, one per line, and `attach` streams the
//! raw output of a terminal.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::hub::{Config, Hub};
use crate::platform::{
    LocalListener as UnixListener, LocalStream as UnixStream, restrict_permissions,
};
use crate::rpc;

/// A client that stops reading is dropped after this long.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_REQUEST: u64 = 8 * 1024 * 1024;

pub fn socket_path(data_dir: &Path) -> PathBuf {
    data_dir.join("orpheus.sock")
}

/// Identifies this build, so the app can tell an outdated daemon apart.
pub fn build_id() -> String {
    let stamp = std::env::current_exe()
        .and_then(std::fs::metadata)
        .ok()
        .and_then(|m| {
            let at = m
                .modified()
                .ok()?
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?;
            Some(format!("{}-{}", at.as_secs(), m.len()))
        })
        .unwrap_or_default();
    format!("{} {stamp}", env!("CARGO_PKG_VERSION"))
}

struct Daemon {
    hub: Arc<Hub>,
    build: String,
    socket: PathBuf,
    subscribers: Arc<Mutex<Vec<mpsc::Sender<String>>>>,
    stopping: AtomicBool,
}

/// Serves until a `shutdown` request. Returns right away if another daemon
/// already owns the data folder.
pub fn serve(config: Config) -> Result<()> {
    std::fs::create_dir_all(&config.data_dir)?;
    restrict_permissions(&config.data_dir, 0o700)?;
    let lock = File::create(config.data_dir.join("daemon.lock"))?;
    if lock.try_lock().is_err() {
        return Ok(());
    }
    let build = build_id();
    let socket = socket_path(&config.data_dir);
    let hub = Hub::start(config)?;

    let subscribers: Arc<Mutex<Vec<mpsc::Sender<String>>>> = Arc::default();
    let listeners = subscribers.clone();
    hub.subscribe(move |event| {
        if let Ok(line) = serde_json::to_string(&event) {
            listeners
                .lock()
                .unwrap()
                .retain(|s| s.send(line.clone()).is_ok());
        }
    });

    // The lock is ours, so a socket file left behind belongs to nobody.
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket)
        .with_context(|| format!("listening on {}", socket.display()))?;
    restrict_permissions(&socket, 0o600)?;

    let daemon = Arc::new(Daemon {
        hub,
        build,
        socket,
        subscribers,
        stopping: AtomicBool::new(false),
    });
    for stream in listener.incoming() {
        if daemon.stopping.load(Ordering::SeqCst) {
            break;
        }
        let Ok(stream) = stream else { continue };
        let daemon = daemon.clone();
        std::thread::spawn(move || {
            if let Err(e) = handle(&daemon, stream) {
                eprintln!("orpheus daemon: {e:#}");
            }
        });
    }
    // Windows keeps the file while the listener is open.
    drop(listener);
    let _ = std::fs::remove_file(&daemon.socket);
    Ok(())
}

fn write_line(stream: &mut UnixStream, value: &Value) -> Result<()> {
    let mut line = value.to_string();
    line.push('\n');
    stream.write_all(line.as_bytes())?;
    Ok(())
}

fn handle(daemon: &Daemon, stream: UnixStream) -> Result<()> {
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.by_ref().take(MAX_REQUEST).read_line(&mut line)?;
    if line.is_empty() {
        return Ok(());
    }
    let request: Value = serde_json::from_str(&line)?;
    let method = request["method"].as_str().unwrap_or_default();
    let params = &request["params"];
    let mut stream = stream;
    match method {
        "subscribe" => subscribe(daemon, stream, reader),
        "attach" => attach(daemon, stream, reader, params),
        "hello" => {
            // Terminals count too: an update must not take one down.
            let running = daemon.hub.running() + daemon.hub.terminals().len();
            write_line(
                &mut stream,
                &json!({ "result": { "build": daemon.build, "running": running } }),
            )
        }
        "shutdown" => shutdown(daemon, stream),
        _ => {
            let answer = match rpc::dispatch(&daemon.hub, method, params) {
                Ok(result) => json!({ "result": result }),
                Err(e) => json!({ "error": format!("{e:#}") }),
            };
            write_line(&mut stream, &answer)
        }
    }
}

/// Blocks until the client hangs up.
fn wait_for_hangup(mut reader: BufReader<UnixStream>) {
    let mut sink = [0u8; 256];
    while matches!(reader.read(&mut sink), Ok(n) if n > 0) {}
}

fn subscribe(daemon: &Daemon, mut stream: UnixStream, reader: BufReader<UnixStream>) -> Result<()> {
    let (send, events) = mpsc::channel::<String>();
    daemon.subscribers.lock().unwrap().push(send);
    write_line(&mut stream, &json!({ "result": null }))?;
    std::thread::spawn(move || {
        for mut line in events {
            line.push('\n');
            if stream.write_all(line.as_bytes()).is_err() {
                let _ = stream.shutdown(std::net::Shutdown::Both);
                break;
            }
        }
    });
    wait_for_hangup(reader);
    Ok(())
}

fn attach(
    daemon: &Daemon,
    mut stream: UnixStream,
    reader: BufReader<UnixStream>,
    params: &Value,
) -> Result<()> {
    let id = params["id"].as_str().context("missing id")?.to_string();
    let (send, output) = mpsc::channel::<Vec<u8>>();
    let sink = daemon.hub.attach(
        &id,
        Box::new(move |data| {
            let _ = send.send(data.to_vec());
        }),
    );
    let sink = match sink {
        Ok(sink) => sink,
        Err(e) => return write_line(&mut stream, &json!({ "error": format!("{e:#}") })),
    };
    let replay = output.recv()?;
    write_line(
        &mut stream,
        &json!({ "result": { "replay": replay.len() } }),
    )?;
    stream.write_all(&replay)?;
    std::thread::spawn(move || {
        for data in output {
            if stream.write_all(&data).is_err() {
                let _ = stream.shutdown(std::net::Shutdown::Both);
                break;
            }
        }
    });
    wait_for_hangup(reader);
    daemon.hub.detach(&id, sink);
    Ok(())
}

fn shutdown(daemon: &Daemon, mut stream: UnixStream) -> Result<()> {
    daemon.stopping.store(true, Ordering::SeqCst);
    daemon.hub.shutdown();
    // Gives the exit of each process time to be recorded.
    std::thread::sleep(Duration::from_millis(200));
    write_line(&mut stream, &json!({ "result": null }))?;
    // Wakes the accept loop so it sees the flag.
    if UnixStream::connect(&daemon.socket).is_err() {
        bail!("could not stop the daemon");
    }
    Ok(())
}
