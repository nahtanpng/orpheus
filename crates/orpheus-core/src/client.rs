//! Talks to the daemon. See `daemon` for the protocol.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::{Value, json};

use crate::daemon::socket_path;
use crate::hub::HubEvent;
use crate::platform::LocalStream as UnixStream;

#[derive(Debug, Clone)]
pub struct Client {
    socket: PathBuf,
}

/// An open terminal. Dropping it stops the output.
pub struct Terminal(UnixStream);

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

impl Client {
    pub fn new(data_dir: &Path) -> Self {
        Client {
            socket: socket_path(data_dir),
        }
    }

    fn open(&self, method: &str, params: Value) -> Result<(BufReader<UnixStream>, Value)> {
        let mut stream =
            UnixStream::connect(&self.socket).context("the Orpheus daemon is not running")?;
        let mut request = json!({ "method": method, "params": params }).to_string();
        request.push('\n');
        stream.write_all(request.as_bytes())?;
        let mut reader = BufReader::new(stream);
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let mut answer: Value =
            serde_json::from_str(&line).context("the Orpheus daemon closed the connection")?;
        if let Some(error) = answer["error"].as_str() {
            bail!("{error}");
        }
        Ok((reader, answer["result"].take()))
    }

    pub fn call(&self, method: &str, params: Value) -> Result<Value> {
        Ok(self.open(method, params)?.1)
    }

    /// The events from now on. The iterator ends when the daemon goes away.
    pub fn events(&self) -> Result<impl Iterator<Item = HubEvent> + use<>> {
        let (reader, _) = self.open("subscribe", Value::Null)?;
        Ok(reader
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| serde_json::from_str(&line).ok()))
    }

    /// Calls `sink` with the whole replay first and then with each new chunk.
    pub fn attach(&self, id: &str, sink: impl Fn(Vec<u8>) + Send + 'static) -> Result<Terminal> {
        let (mut reader, result) = self.open("attach", json!({ "id": id }))?;
        let length = result["replay"]
            .as_u64()
            .ok_or_else(|| anyhow!("invalid answer from the daemon"))?;
        let mut replay = vec![0; length as usize];
        reader.read_exact(&mut replay)?;
        let handle = Terminal(reader.get_ref().try_clone()?);
        sink(replay);
        std::thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            while let Ok(n @ 1..) = reader.read(&mut chunk) {
                sink(chunk[..n].to_vec());
            }
        });
        Ok(handle)
    }
}
