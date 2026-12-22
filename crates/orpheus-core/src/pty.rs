//! A process in a pseudo-terminal, with a buffer to reopen the terminal.

use std::collections::{BTreeMap, VecDeque};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result};
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

const BUFFER_LIMIT: usize = 512 * 1024;

pub type Sink = Box<dyn Fn(&[u8]) + Send>;

#[derive(Default)]
struct Output {
    buffer: VecDeque<u8>,
    sinks: BTreeMap<u64, Sink>,
    next_sink: u64,
}

pub struct Pty {
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    /// Ends the agent together with what it started.
    #[cfg(windows)]
    job: Option<crate::platform::Job>,
    output: Arc<Mutex<Output>>,
}

pub struct Spawn<'a> {
    pub program: &'a str,
    pub args: &'a [String],
    pub cwd: &'a str,
    pub env: &'a [(String, String)],
}

/// Inherited variables that would make the agent think it runs inside another tool.
fn is_foreign_env(key: &str) -> bool {
    key.starts_with("ORCA_")
        || key.starts_with("ORPHEUS_")
        || key == "CLAUDECODE"
        || key == "CLAUDE_CODE_ENTRYPOINT"
        || key == "CLAUDE_CODE_SESSION_ID"
}

impl Pty {
    pub fn spawn(
        spec: Spawn<'_>,
        on_output: impl Fn() + Send + 'static,
        on_exit: impl FnOnce(u32) + Send + 'static,
    ) -> Result<Arc<Pty>> {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 32,
                cols: 110,
                pixel_width: 0,
                pixel_height: 0,
            })
            .context("opening the pseudo-terminal")?;

        let (program, leading) = crate::platform::launch_target(spec.program);
        let mut cmd = CommandBuilder::new(&program);
        cmd.args(&leading);
        cmd.args(spec.args);
        cmd.cwd(spec.cwd);
        for (key, _) in std::env::vars() {
            if is_foreign_env(&key) {
                cmd.env_remove(key);
            }
        }
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        for (k, v) in spec.env {
            cmd.env(k, v);
        }

        let mut child = pair
            .slave
            .spawn_command(cmd)
            .with_context(|| format!("running {}", spec.program))?;
        drop(pair.slave);

        #[cfg(windows)]
        let job = child.as_raw_handle().and_then(|handle| {
            let job = crate::platform::Job::new().ok()?;
            job.assign(handle).ok()?;
            Some(job)
        });
        let mut reader = pair.master.try_clone_reader()?;
        let writer = Arc::new(Mutex::new(pair.master.take_writer()?));
        let output = Arc::new(Mutex::new(Output::default()));
        let pty = Arc::new(Pty {
            killer: Mutex::new(child.clone_killer()),
            #[cfg(windows)]
            job,
            master: Mutex::new(pair.master),
            writer: writer.clone(),
            output: output.clone(),
        });

        std::thread::spawn(move || {
            let mut chunk = [0u8; 8192];
            // ConPTY opens with a cursor position query and waits for the answer.
            #[cfg(windows)]
            let mut starting = true;
            loop {
                let n = match reader.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                #[cfg_attr(not(windows), allow(unused_mut))]
                let mut data = &chunk[..n];
                // Answered here and kept out of the buffer: a terminal that opens
                // later would replay it and answer again, into the agent's input.
                #[cfg(windows)]
                let without_query: Vec<u8>;
                #[cfg(windows)]
                if starting && let Some(at) = data.windows(4).position(|w| w == b"\x1b[6n") {
                    starting = false;
                    answer_queries(b"\x1b[6n", &writer);
                    without_query = [&data[..at], &data[at + 4..]].concat();
                    data = &without_query;
                    if data.is_empty() {
                        continue;
                    }
                }
                {
                    let mut out = output.lock().unwrap();
                    out.buffer.extend(data);
                    let excess = out.buffer.len().saturating_sub(BUFFER_LIMIT);
                    out.buffer.drain(..excess);
                    if out.sinks.is_empty() {
                        answer_queries(data, &writer);
                    }
                    for sink in out.sinks.values() {
                        sink(data);
                    }
                }
                on_output();
            }
        });
        std::thread::spawn(move || {
            let code = child.wait().map_or(1, |s| s.exit_code());
            on_exit(code);
        });
        Ok(pty)
    }

    pub fn write(&self, data: &[u8]) -> Result<()> {
        let mut w = self.writer.lock().unwrap();
        w.write_all(data)?;
        w.flush()?;
        Ok(())
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        self.master.lock().unwrap().resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
    }

    /// Delivers what already came out and then receives the rest, with no gap or repeat.
    /// The first call of the sink is always the replay. Returns the id to detach with.
    pub fn attach(&self, sink: Sink) -> u64 {
        let mut out = self.output.lock().unwrap();
        let (a, b) = out.buffer.as_slices();
        let snapshot = [a, b].concat();
        sink(&snapshot);
        out.next_sink += 1;
        let id = out.next_sink;
        out.sinks.insert(id, sink);
        id
    }

    pub fn detach(&self, sink: u64) {
        self.output.lock().unwrap().sinks.remove(&sink);
    }

    /// The last lines written to the terminal, without escape sequences.
    pub fn tail(&self, lines: usize) -> String {
        let out = self.output.lock().unwrap();
        let (a, b) = out.buffer.as_slices();
        let text = plain(&String::from_utf8_lossy(&[a, b].concat()));
        let kept: Vec<&str> = text
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.is_empty())
            .collect();
        kept[kept.len().saturating_sub(lines)..].join("\n")
    }

    /// Hangs up everything in the foreground of the terminal, like closing it.
    /// Windows has no hang-up: `kill` ends the whole tree there.
    pub fn hang_up(&self) {
        #[cfg(unix)]
        if let Some(group) = self.master.lock().unwrap().process_group_leader() {
            // SAFETY: plain signal to a group id the terminal just reported.
            unsafe { libc::killpg(group, libc::SIGHUP) };
        }
    }

    pub fn kill(&self) {
        let _ = self.killer.lock().unwrap().kill();
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.kill();
        }
    }
}

/// Skips a title or link, which runs to BEL or ESC \.
fn skip_title(chars: &mut std::str::Chars<'_>) {
    if chars.by_ref().find(|&c| c == '\x07' || c == '\x1b') == Some('\x1b') {
        chars.next();
    }
}

/// Drops escape sequences. TUIs move the cursor instead of writing spaces and
/// line breaks, so those moves become them.
fn plain(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => match chars.next() {
                Some('[') => {
                    let end = chars.by_ref().find(|c| ('@'..='~').contains(c));
                    match end {
                        Some('C' | 'G') => out.push(' '),
                        Some('H' | 'B' | 'd') => out.push('\n'),
                        _ => {}
                    }
                }
                Some(']') => skip_title(&mut chars),
                _ => {}
            },
            '\n' | '\t' => out.push(c),
            c if !c.is_control() => out.push(c),
            _ => {}
        }
    }
    out
}

/// With no terminal open on screen nobody answers the TUI's queries, and some
/// (Codex, for example) hang waiting for the cursor position.
fn answer_queries(data: &[u8], writer: &Mutex<Box<dyn Write + Send>>) {
    let has = |q: &[u8]| data.windows(q.len()).any(|w| w == q);
    let mut reply = Vec::new();
    if has(b"\x1b[6n") {
        reply.extend_from_slice(b"\x1b[1;1R");
    }
    if has(b"\x1b[c") {
        reply.extend_from_slice(b"\x1b[?1;2c");
    }
    if !reply.is_empty() {
        let mut w = writer.lock().unwrap();
        let _ = w.write_all(&reply);
        let _ = w.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_sequences_leave_readable_text() {
        let raw = "\x1b]0;title\x07\x1b[32mDone\x1b[0m\x1b[1Cnow\r\n\x1b[3;1Hnext";
        assert_eq!(plain(raw), "Done now\n\nnext");
    }
}
