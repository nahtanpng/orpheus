//! Manual test with the real Claude Code: Orpheus answers a question and a
//! permission request. Usage: cargo run --example smoke_question -- <empty folder>

use std::path::PathBuf;
use std::time::{Duration, Instant};

use orpheus_core::launch::Programs;
use orpheus_core::question::Answer;
use orpheus_core::{AgentState, Config, CreateAgent, Hub};

fn main() -> anyhow::Result<()> {
    let home = PathBuf::from(std::env::args().nth(1).expect("pass a folder"));
    std::fs::create_dir_all(home.join("repo"))?;
    let home = orpheus_core::platform::canonical(&home)?;
    let claude = home.join("claude-manual");
    orpheus_core::test_support::script(
        &claude,
        "#!/bin/sh\nexec claude --permission-mode default --model=claude-haiku-5-5 \"$@\"\n",
    );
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
        programs: Programs {
            claude: claude.to_string_lossy().into_owned(),
            ..Default::default()
        },
    })?;
    let agent = hub.create_agent(CreateAgent {
        project: home.join("repo").to_string_lossy().into_owned(),
        prompt: "First use AskUserQuestion to ask which color I prefer (blue or green). Then run the bash command `echo COLOR > color.txt`, replacing COLOR with the answer. Finally reply only DONE.".into(),
        ..Default::default()
    })?;
    let start = Instant::now();
    let mut last = None;
    while start.elapsed() < Duration::from_secs(90) {
        let a = hub.agent(&agent.id)?;
        if last != Some(a.state) {
            println!(
                "{:>3}s {:?} {}",
                start.elapsed().as_secs(),
                a.state,
                a.last_message
            );
            last = Some(a.state);
        }
        if let Some(q) = a.question {
            std::thread::sleep(Duration::from_secs(2));
            println!(
                "     question {:?}: {} | {} | {:?}",
                q.kind, q.text, q.detail, q.options
            );
            let answer = Answer {
                question_id: q.id,
                allow: q.options.is_empty().then_some(true),
                choice: (!q.options.is_empty()).then_some(1),
                message: None,
                release: false,
            };
            println!("     answered: {:?}", hub.answer(&agent.id, answer));
        }
        if a.state == AgentState::Done {
            break;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    println!(
        "color.txt = {:?}",
        std::fs::read_to_string(home.join("repo/color.txt"))
    );
    hub.shutdown();
    Ok(())
}
