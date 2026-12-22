//! Manual test with the real Claude Code: two bots talking.
//! Usage: cargo run --example smoke -- <empty folder> (after `cargo build -p orpheus-cli`)

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use orpheus_core::launch::Programs;
use orpheus_core::{AgentState, Config, CreateAgent, Hub};

fn main() -> anyhow::Result<()> {
    let home = PathBuf::from(std::env::args().nth(1).expect("pass a folder"));
    std::fs::create_dir_all(home.join("repo"))?;
    let home = orpheus_core::platform::canonical(&home)?;
    let repo = home.join("repo");
    for (name, soul) in [
        (
            "dev",
            "You are a test bot. Follow the request to the letter, without exploring the repository.",
        ),
        (
            "reviewer",
            "You are a test bot. When you get a question, reply APPROVED with the command shown at the end of it and stop.",
        ),
    ] {
        let dir = home.join("bots").join(name);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("bot.json"), r#"{"agent":"claude"}"#)?;
        std::fs::write(dir.join("SOUL.md"), soul)?;
    }
    let cli = std::env::current_exe()?
        .parent()
        .unwrap()
        .join(if cfg!(windows) {
            "../orpheus.exe"
        } else {
            "../orpheus"
        });
    let cli = orpheus_core::platform::canonical(&cli)?;
    let hub = Hub::start(Config {
        data_dir: home.join("data"),
        bots_dir: home.join("bots"),
        worktrees_dir: home.join("worktrees"),
        cli_command: vec![cli.to_string_lossy().into_owned()],
        programs: Programs::default(),
    })?;
    let dev = hub.create_agent(CreateAgent {
        project: repo.to_string_lossy().into_owned(),
        bot: Some("dev".into()),
        prompt: "Ask the reviewer bot (subject: test, body: approve) using orpheus send and end your turn. When the reply arrives, write only: got it.".into(),
        ..Default::default()
    })?;

    let start = Instant::now();
    let mut seen: HashMap<String, AgentState> = HashMap::new();
    let mut messages = 0;
    let screens: Arc<Mutex<HashMap<String, Vec<u8>>>> = Default::default();
    while start.elapsed() < Duration::from_secs(150) {
        for a in hub.agents() {
            if !seen.contains_key(&a.id) {
                let (screens, id) = (screens.clone(), a.id.clone());
                let _ = hub.attach(
                    &a.id,
                    Box::new(move |d| {
                        screens
                            .lock()
                            .unwrap()
                            .entry(id.clone())
                            .or_default()
                            .extend_from_slice(d);
                    }),
                );
            }
            if seen.insert(a.id.clone(), a.state) != Some(a.state) {
                println!(
                    "{:>3}s {:?} -> {:?} waiting={:?} | {}",
                    start.elapsed().as_secs(),
                    a.bot,
                    a.state,
                    a.waiting_on,
                    a.last_message
                );
            }
        }
        let all = hub.messages()?;
        for m in &all[messages..] {
            println!(
                "     message {:?}: {} -> {}: {}",
                m.kind, m.from_name, m.to_name, m.body
            );
        }
        messages = all.len();
        let dev_now = hub.agent(&dev.id)?;
        if messages >= 2 && dev_now.state == AgentState::Done && dev_now.waiting_on.is_none() {
            println!("OK");
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    for a in hub.agents() {
        let screen = screens
            .lock()
            .unwrap()
            .get(&a.id)
            .cloned()
            .unwrap_or_default();
        let tail = &screen[screen.len().saturating_sub(2500)..];
        let text = String::from_utf8_lossy(tail).replace('\x1b', "␛");
        println!("--- screen {:?}\n{text}", a.bot);
    }
    hub.shutdown();
    Ok(())
}
