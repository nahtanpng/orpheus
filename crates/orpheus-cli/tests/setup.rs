//! The setup script of a new worktree, reporting through the real CLI.

use std::time::{Duration, Instant};

use orpheus_core::agent::Setup;
use orpheus_core::launch::Programs;
use orpheus_core::platform::canonical;
use orpheus_core::test_support::{script, sh_path, shell, true_program};
use orpheus_core::{Config, CreateAgent, Hub, worktree};

fn until(what: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !what() {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_failed_setup_can_be_retried_or_skipped_from_the_terminal() {
    let dir = tempfile::tempdir().unwrap();
    let root = canonical(dir.path()).unwrap();
    let repo = root.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.email", "test@example.com"],
        &["config", "user.name", "Test"],
        &["config", "commit.gpgsign", "false"],
    ] {
        worktree::git(&repo, args).unwrap();
    }
    let tries = root.join("tries");
    std::fs::write(
        repo.join(".orpheus.toml"),
        format!("setup = \"echo x >> {}; exit 4\"\n", sh_path(&tries)),
    )
    .unwrap();
    worktree::git(&repo, &["add", "."]).unwrap();
    worktree::git(&repo, &["commit", "-q", "-m", "init"]).unwrap();

    let started = root.join("started");
    let fake = root.join("fake-claude");
    script(
        &fake,
        // `-p` is the call that names the branch, not the agent starting.
        &format!(
            "#!/bin/sh\n[ \"$1\" = -p ] && exit 0\ntouch {}\nexec cat\n",
            sh_path(&started)
        ),
    );

    let hub = Hub::start(Config {
        data_dir: root.join("data"),
        bots_dir: root.join("bots"),
        worktrees_dir: root.join("worktrees"),
        cli_command: vec![env!("CARGO_BIN_EXE_orpheus").into()],
        programs: Programs {
            claude: fake.to_string_lossy().into_owned(),
            codex: true_program(),
            shell: shell(),
            gh: root.join("gh").to_string_lossy().into_owned(),
            ..Programs::default()
        },
    })
    .unwrap();
    let project = repo.to_string_lossy().into_owned();
    let asked = hub.project_setup(&project).unwrap();
    hub.trust_project(&project, &asked.commands).unwrap();
    let id = hub
        .create_agent(CreateAgent {
            project,
            prompt: "do it".into(),
            worktree: true,
            ..Default::default()
        })
        .unwrap()
        .id;

    let setup = || hub.agent(&id).unwrap().setup;
    let runs = || std::fs::read_to_string(&tries).map_or(0, |s| s.lines().count());
    until(|| setup() == Some(Setup::Failed));
    hub.input(&id, "\r").unwrap();
    until(|| runs() == 2 && setup() == Some(Setup::Failed));
    assert!(!started.exists());
    hub.input(&id, "s\r").unwrap();
    until(|| setup().is_none() && started.exists());
    hub.kill_agent(&id);
}
