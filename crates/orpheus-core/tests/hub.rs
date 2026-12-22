//! End-to-end hub with fake agents (a script in place of claude).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use orpheus_core::agent::IssueRef;
use orpheus_core::automations::{Automation, RunStatus};
use orpheus_core::bots::BotSpec;
use orpheus_core::client::Client;
use orpheus_core::daemon;
use orpheus_core::launch::Programs;
use orpheus_core::merge::{Blocker, Method};
use orpheus_core::messages::{MessageKind, SendRequest};
use orpheus_core::platform::canonical;
use orpheus_core::question::Answer;
use orpheus_core::settings::Settings;
use orpheus_core::status::HookEvent;
use orpheus_core::test_support::{script, sh_path, shell, true_program};
use orpheus_core::{
    Agent, AgentState, Config, CreateAgent, Hub, HubEvent, RaceRequest, Runner, WorkerRequest,
    worktree,
};
use serde_json::json;

struct Fixture {
    dir: tempfile::TempDir,
    hub: Arc<Hub>,
    repo: PathBuf,
}

fn fixture() -> Fixture {
    fixture_with(|_| {})
}

/// `seed` writes into the data folder before the hub starts.
fn fixture_with(seed: impl FnOnce(&std::path::Path)) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let root = canonical(dir.path()).unwrap();
    std::fs::create_dir_all(root.join("data")).unwrap();
    seed(&root.join("data"));
    let repo = root.join("repo");
    std::fs::create_dir(&repo).unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.email", "test@example.com"],
        &["config", "user.name", "Test"],
        &["config", "commit.gpgsign", "false"],
        // A global `core.autocrlf` would rewrite the files these tests compare.
        &["config", "core.autocrlf", "false"],
    ] {
        worktree::git(&repo, args).unwrap();
    }
    std::fs::write(repo.join("a.txt"), "one\n").unwrap();
    worktree::git(&repo, &["add", "."]).unwrap();
    worktree::git(&repo, &["commit", "-q", "-m", "init"]).unwrap();

    // The fake agent echoes whatever it receives.
    let fake = root.join("fake-claude");
    script(&fake, "#!/bin/sh\nstty -echo\nexec cat\n");

    for name in ["dev", "reviewer"] {
        let bot = root.join("bots").join(name);
        std::fs::create_dir_all(&bot).unwrap();
        std::fs::write(bot.join("bot.json"), r#"{"agent":"claude"}"#).unwrap();
        std::fs::write(bot.join("SOUL.md"), format!("# {name}")).unwrap();
    }

    let hub = Hub::start(Config {
        data_dir: root.join("data"),
        bots_dir: root.join("bots"),
        worktrees_dir: root.join("worktrees"),
        cli_command: vec!["true".into()],
        programs: Programs {
            claude: fake.to_string_lossy().into_owned(),
            codex: true_program(),
            shell: shell(),
            gh: root.join("gh").to_string_lossy().into_owned(),
            ..Programs::default()
        },
    })
    .unwrap();
    Fixture { dir, hub, repo }
}

fn event(name: &str) -> HookEvent {
    HookEvent {
        hook_event_name: name.into(),
        ..Default::default()
    }
}

fn terminal(hub: &Hub, id: &str) -> Arc<Mutex<Vec<u8>>> {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    hub.attach(
        id,
        Box::new(move |d| sink.lock().unwrap().extend_from_slice(d)),
    )
    .unwrap();
    seen
}

fn wait_for(what: &str, mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "waiting for {what}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn contains(buf: &Mutex<Vec<u8>>, needle: &str) -> bool {
    String::from_utf8_lossy(&buf.lock().unwrap()).contains(needle)
}

fn new_dev(f: &Fixture, tree: bool) -> orpheus_core::Agent {
    f.hub
        .create_agent(CreateAgent {
            project: f.repo.to_string_lossy().into_owned(),
            bot: Some("dev".into()),
            prompt: "Fix the login".into(),
            worktree: tree,
            ..Default::default()
        })
        .unwrap()
}

#[test]
fn worktree_and_diff() {
    let f = fixture();
    // A user setting that renames the prefixes the interface relies on.
    worktree::git(&f.repo, &["config", "diff.mnemonicPrefix", "true"]).unwrap();
    let a = new_dev(&f, true);
    assert_eq!(a.branch.as_deref(), Some("fix-login"));
    let tree = Path::new(a.worktree.as_deref().unwrap());
    assert!(tree.starts_with(canonical(f.dir.path()).unwrap().join("worktrees")));

    std::fs::write(tree.join("a.txt"), "two\n").unwrap();
    std::fs::write(tree.join("new.txt"), "x\ny\n").unwrap();
    let files = f.hub.diff_stats(&a.id).unwrap();
    assert_eq!(files.iter().map(|s| s.added).sum::<u32>(), 3);
    assert_eq!(files.iter().map(|s| s.removed).sum::<u32>(), 1);
    let patch = f.hub.diff_patch(&a.id).unwrap();
    assert!(patch.contains("diff --git a/a.txt b/a.txt"), "{patch}");

    // With uncommitted changes the worktree is not removed.
    assert!(f.hub.archive_agent(&a.id, true, false).is_err());
    assert!(tree.join("new.txt").exists());

    // A second agent with the same title gets another branch.
    let b = new_dev(&f, true);
    assert_eq!(b.branch.as_deref(), Some("fix-login-2"));
    f.hub.shutdown();
}

#[test]
fn question_and_reply_between_bots() {
    let f = fixture();
    let dev = new_dev(&f, false);
    f.hub.handle_hook(&dev.id, &event("UserPromptSubmit"));

    let question = f
        .hub
        .send(
            &dev.id,
            SendRequest {
                to: "bot:reviewer".into(),
                kind: MessageKind::Question,
                subject: "Review round 1".into(),
                body: "/tmp/x".into(),
                worktree: None,
            },
        )
        .unwrap();
    let reviewer = f.hub.agent(&question.to_agent).unwrap();
    assert_eq!(reviewer.bot.as_deref(), Some("reviewer"));
    assert_eq!(reviewer.title, "Review round 1");
    assert_eq!(
        f.hub.agent(&dev.id).unwrap().waiting_on.as_deref(),
        Some("bot:reviewer")
    );

    let dev_screen = terminal(&f.hub, &dev.id);
    f.hub.handle_hook(&reviewer.id, &event("UserPromptSubmit"));
    let reply = SendRequest {
        kind: MessageKind::Reply,
        body: "APPROVED".into(),
        ..Default::default()
    };
    f.hub.send(&reviewer.id, reply).unwrap();

    // The dev is still working: the reply waits for the end of the turn.
    std::thread::sleep(Duration::from_millis(200));
    assert!(!contains(&dev_screen, "APPROVED"));
    f.hub.handle_hook(&dev.id, &event("Stop"));
    wait_for("the reply in the dev terminal", || {
        contains(&dev_screen, "APPROVED")
    });
    let dev_now = f.hub.agent(&dev.id).unwrap();
    assert_eq!(dev_now.state, AgentState::Working);
    assert_eq!(dev_now.waiting_on, None);

    // The second round reuses the same reviewer session.
    let again = f
        .hub
        .send(
            &dev.id,
            SendRequest {
                to: "bot:reviewer".into(),
                kind: MessageKind::Question,
                body: "round 2".into(),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(again.to_agent, reviewer.id);
    assert_eq!(again.thread, question.thread);
    f.hub.shutdown();
}

#[test]
fn rejects_bad_requests() {
    let f = fixture();
    let dev = new_dev(&f, false);
    let send = |to: &str, kind, body: &str| {
        f.hub.send(
            &dev.id,
            SendRequest {
                to: to.into(),
                kind,
                body: body.into(),
                ..Default::default()
            },
        )
    };
    assert!(send("bot:../x", MessageKind::Question, "hi").is_err());
    assert!(send("bot:reviewer", MessageKind::Reply, "hi").is_err());
    assert!(send("bot:reviewer", MessageKind::Question, "  ").is_err());
    assert!(send("someone", MessageKind::Note, "hi").is_err());
    f.hub.shutdown();
}

#[test]
fn hook_server_requires_the_token() {
    let f = fixture();
    let _ = new_dev(&f, false);
    let addr = f.hub.url().trim_start_matches("http://").to_string();
    let mut stream = std::net::TcpStream::connect(addr).unwrap();
    use std::io::{Read, Write};
    stream
        .write_all(b"GET /agents HTTP/1.1\r\nHost: x\r\nConnection: close\r\nAuthorization: Bearer wrong\r\n\r\n")
        .unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    assert!(response.starts_with("HTTP/1.1 401"), "{response}");
    f.hub.shutdown();
}

fn request(tool: &str, input: serde_json::Value) -> HookEvent {
    HookEvent {
        tool_name: Some(tool.into()),
        tool_input: input,
        ..event("PermissionRequest")
    }
}

#[test]
fn permission_is_answered_through_the_hook() {
    let f = fixture();
    let a = new_dev(&f, false);
    let hub = f.hub.clone();
    let id = a.id.clone();
    let hook = std::thread::spawn(move || {
        hub.ask(
            &id,
            &request("Bash", serde_json::json!({ "command": "make deploy" })),
        )
    });
    wait_for("the question", || {
        f.hub.agent(&a.id).unwrap().question.is_some()
    });
    let now = f.hub.agent(&a.id).unwrap();
    assert_eq!(now.state, AgentState::NeedsYou);
    let q = now.question.unwrap();
    assert_eq!(q.detail, "make deploy");

    let answer = |id: &str| Answer {
        question_id: id.into(),
        allow: Some(true),
        ..Default::default()
    };
    assert!(f.hub.answer(&a.id, answer("other")).is_err());
    f.hub.answer(&a.id, answer(&q.id)).unwrap();
    let decision = hook.join().unwrap().unwrap();
    assert_eq!(
        decision["hookSpecificOutput"]["decision"]["behavior"],
        "allow"
    );
    assert_eq!(f.hub.agent(&a.id).unwrap().state, AgentState::Working);
    f.hub.shutdown();
}

#[test]
fn answering_in_the_terminal_releases_the_hook() {
    let f = fixture();
    let a = new_dev(&f, false);
    let hub = f.hub.clone();
    let id = a.id.clone();
    let hook = std::thread::spawn(move || {
        hub.ask(
            &id,
            &request("Bash", serde_json::json!({ "command": "ls" })),
        )
    });
    wait_for("the question", || {
        f.hub.agent(&a.id).unwrap().question.is_some()
    });
    f.hub.input(&a.id, "1").unwrap();
    assert!(hook.join().unwrap().is_none());
    assert!(f.hub.agent(&a.id).unwrap().question.is_none());
    f.hub.shutdown();
}

fn commit(dir: &Path, file: &str, content: &str) {
    std::fs::write(dir.join(file), content).unwrap();
    worktree::git(dir, &["add", "."]).unwrap();
    worktree::git(dir, &["commit", "-q", "-m", file]).unwrap();
}

#[test]
fn local_merge_needs_a_clean_tree_and_aborts_on_conflict() {
    let f = fixture();
    let a = new_dev(&f, true);
    let tree = PathBuf::from(a.worktree.clone().unwrap());
    assert_eq!(
        f.hub.merge_plan(&a.id).unwrap().blocker,
        Some(Blocker::Empty)
    );
    std::fs::write(tree.join("b.txt"), "new\n").unwrap();
    assert_eq!(
        f.hub.merge_plan(&a.id).unwrap().blocker,
        Some(Blocker::Dirty)
    );

    commit(&tree, "a.txt", "from the agent\n");
    commit(&f.repo, "a.txt", "from the base\n");
    let plan = f.hub.merge_plan(&a.id).unwrap();
    assert_eq!(plan.blocker, None);
    let err = f
        .hub
        .merge(&a.id, None, &plan.head, Method::Merge)
        .unwrap_err();
    assert!(err.to_string().contains("conflict"), "{err}");
    assert_eq!(
        std::fs::read_to_string(f.repo.join("a.txt")).unwrap(),
        "from the base\n"
    );
    assert!(worktree::git(&f.repo, &["rev-parse", "-q", "--verify", "MERGE_HEAD"]).is_err());
    f.hub.shutdown();
}

#[test]
fn local_merge_brings_the_branch_in() {
    let f = fixture();
    let a = new_dev(&f, true);
    commit(Path::new(a.worktree.as_deref().unwrap()), "c.txt", "c\n");
    let plan = f.hub.merge_plan(&a.id).unwrap();
    assert!(
        f.hub
            .merge(&a.id, None, "other-commit", Method::Merge)
            .is_err()
    );
    f.hub
        .merge(&a.id, plan.pr, &plan.head, Method::Merge)
        .unwrap();
    assert!(f.repo.join("c.txt").exists());
    f.hub.shutdown();
}

#[test]
fn bots_are_created_edited_and_moved_to_trash() {
    let f = fixture();
    let spec = |name: &str| BotSpec {
        name: name.into(),
        role: "reviews texts".into(),
        agent: orpheus_core::AgentKind::Claude,
        model: Some("  ".into()),
        effort: None,
        avatar: Some("owl".into()),
    };
    assert!(f.hub.save_bot(&spec("../outside"), true).is_err());
    f.hub.save_bot(&spec("lia"), true).unwrap();
    assert!(f.hub.save_bot(&spec("lia"), true).is_err());
    f.hub.save_bot_doc("lia", "SOUL.md", "# lia\nnew").unwrap();
    assert!(f.hub.save_bot_doc("lia", "bot.json", "{}").is_err());
    f.hub.save_bot(&spec("lia"), false).unwrap();
    let lia = f.hub.bots().into_iter().find(|b| b.name == "lia").unwrap();
    assert_eq!(
        (lia.role.as_str(), lia.soul.as_str(), lia.model),
        ("reviews texts", "# lia\nnew", None)
    );
    f.hub.remove_bot("lia").unwrap();
    assert!(f.hub.bots().iter().all(|b| b.name != "lia"));
    assert!(
        f.dir
            .path()
            .join("deleted-bots")
            .read_dir()
            .unwrap()
            .next()
            .is_some()
    );
    f.hub.shutdown();
}

#[test]
fn the_daemon_runs_agents_for_its_clients() {
    let dir = tempfile::tempdir().unwrap();
    let root = canonical(dir.path()).unwrap();
    let fake = root.join("fake-claude");
    script(&fake, "#!/bin/sh\nstty -echo\necho ready\nexec cat\n");
    let config = Config {
        data_dir: root.join("data"),
        bots_dir: root.join("bots"),
        worktrees_dir: root.join("worktrees"),
        cli_command: vec!["true".into()],
        programs: Programs {
            claude: fake.to_string_lossy().into_owned(),
            codex: true_program(),
            shell: shell(),
            gh: root.join("gh").to_string_lossy().into_owned(),
            ..Programs::default()
        },
    };
    let server = std::thread::spawn(move || daemon::serve(config).unwrap());
    let client = Client::new(&root.join("data"));
    wait_for("the daemon", || client.call("hello", json!(null)).is_ok());

    let events = client.events().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    std::thread::spawn(move || events.for_each(|e| sink.lock().unwrap().push(e)));

    let project = root.to_string_lossy().into_owned();
    let agent = client
        .call(
            "create_agent",
            json!({ "request": { "project": project, "prompt": "Hello" } }),
        )
        .unwrap();
    let id = agent["id"].as_str().unwrap().to_string();
    wait_for("the agent event", || {
        seen.lock()
            .unwrap()
            .iter()
            .any(|e| matches!(e, HubEvent::Agent { agent } if agent.id == id))
    });

    // Two clients watch the same terminal.
    let screen = || {
        let buffer = Arc::new(Mutex::new(Vec::new()));
        let sink = buffer.clone();
        let terminal = client
            .attach(&id, move |d| sink.lock().unwrap().extend(d))
            .unwrap();
        (terminal, buffer)
    };
    let (first, one) = screen();
    let (_second, two) = screen();
    wait_for("the prompt", || contains(&one, "ready"));
    client
        .call("pty_input", json!({ "id": id, "data": "typed\r" }))
        .unwrap();
    wait_for("the echo", || {
        contains(&one, "typed") && contains(&two, "typed")
    });

    // Closing one leaves the other, and the agent keeps running.
    drop(first);
    client
        .call("pty_input", json!({ "id": id, "data": "again\r" }))
        .unwrap();
    wait_for("the second echo", || contains(&two, "again"));
    assert_eq!(client.call("hello", json!(null)).unwrap()["running"], 1);
    assert!(client.call("nope", json!({})).is_err());

    // A project's terminal keeps the daemon alive like an agent does.
    client
        .call("open_terminal", json!({ "project": project }))
        .unwrap();
    assert_eq!(client.call("hello", json!(null)).unwrap()["running"], 2);
    let open = client.call("list_terminals", json!(null)).unwrap();
    assert_eq!(open[0]["name"], "Terminal 1");
    client
        .call("close_terminal", json!({ "id": open[0]["id"] }))
        .unwrap();
    assert_eq!(client.call("hello", json!(null)).unwrap()["running"], 1);

    client.call("shutdown", json!(null)).unwrap();
    server.join().unwrap();
    assert!(client.call("hello", json!(null)).is_err());
}

#[test]
fn an_exited_agent_resumes_its_conversation() {
    let f = fixture();
    // This fake also shows the arguments it received.
    let fake = canonical(f.dir.path()).unwrap().join("fake-claude");
    script(&fake, "#!/bin/sh\necho \"$*\"\nstty -echo\nexec cat\n");

    let a = new_dev(&f, false);
    assert!(f.hub.resume_agent(&a.id).is_err(), "still running");
    let started = HookEvent {
        session_id: Some("session-42".into()),
        ..event("SessionStart")
    };
    f.hub.handle_hook(&a.id, &started);
    f.hub.kill_agent(&a.id);
    wait_for("the exit", || {
        f.hub.agent(&a.id).unwrap().state == AgentState::Exited
    });

    let resumed = f.hub.resume_agent(&a.id).unwrap();
    assert_eq!(resumed.id, a.id);
    assert_eq!(resumed.state, AgentState::Starting);
    let screen = terminal(&f.hub, &a.id);
    wait_for("the resume argument", || {
        contains(&screen, "--resume=session-42")
    });
    assert!(!contains(&screen, "Fix the login"));
    f.hub.shutdown();
}

#[test]
fn the_chat_is_read_from_the_transcript_and_resumes_the_agent() {
    let f = fixture();
    // This fake also shows the arguments it received.
    let fake = canonical(f.dir.path()).unwrap().join("fake-claude");
    script(&fake, "#!/bin/sh\necho \"$*\"\nstty -echo\nexec cat\n");
    let a = new_dev(&f, false);
    let none = f.hub.chat(&a.id, None, None).unwrap();
    assert!(none.entries.is_empty() && none.cursor.is_none() && !none.reset);

    let transcript = f.dir.path().join("session.jsonl");
    let line = |text: &str| {
        let line = json!({"type": "user", "uuid": text, "message": {"content": text}});
        format!("{line}\n")
    };
    std::fs::write(&transcript, line("first")).unwrap();
    let hooked = |path: &Path| HookEvent {
        session_id: Some("session-42".into()),
        transcript_path: Some(path.to_string_lossy().into_owned()),
        ..event("SessionStart")
    };
    f.hub.handle_hook(&a.id, &hooked(&transcript));

    let all = f.hub.chat(&a.id, None, None).unwrap();
    assert_eq!(all.entries.len(), 1);
    let more = f.hub.chat(&a.id, all.cursor.clone(), None).unwrap();
    assert!(more.entries.is_empty() && !more.reset);

    // Rewritten shorter, then replaced by another session.
    std::fs::write(&transcript, line("new")).unwrap();
    let shorter = f.hub.chat(&a.id, all.cursor, None).unwrap();
    assert!(shorter.reset && shorter.entries.len() == 1);
    let other = f.dir.path().join("other.jsonl");
    std::fs::write(&other, line("elsewhere")).unwrap();
    f.hub.handle_hook(&a.id, &hooked(&other));
    let switched = f.hub.chat(&a.id, shorter.cursor, None).unwrap();
    assert!(switched.reset && switched.entries.len() == 1);
    assert!(f.hub.chat(&a.id, None, Some("../x")).is_err());

    // An exited agent keeps its conversation, and a message resumes it.
    f.hub.kill_agent(&a.id);
    wait_for("the exit", || {
        f.hub.agent(&a.id).unwrap().state == AgentState::Exited
    });
    assert_eq!(f.hub.chat(&a.id, None, None).unwrap().entries.len(), 1);
    f.hub.instruct(&a.id, "carry on").unwrap();
    assert_eq!(f.hub.agent(&a.id).unwrap().state, AgentState::Starting);
    let screen = terminal(&f.hub, &a.id);
    wait_for("the resume argument", || {
        contains(&screen, "--resume=session-42") && contains(&screen, "-- carry on")
    });
    f.hub.shutdown();
}

#[test]
fn archived_agents_can_be_listed_and_restored() {
    let f = fixture();
    let a = new_dev(&f, true);
    assert!(f.hub.archived().unwrap().is_empty());
    f.hub.archive_agent(&a.id, false, false).unwrap();
    let list = f.hub.archived().unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].worktree_exists);
    f.hub.unarchive_agent(&a.id).unwrap();
    assert!(f.hub.archived().unwrap().is_empty());
    assert_eq!(f.hub.agent(&a.id).unwrap().state, AgentState::Exited);
    f.hub.shutdown();
}

#[test]
fn settings_are_saved_and_used_by_new_agents() {
    let f = fixture();
    let root = canonical(f.dir.path()).unwrap();
    assert_eq!(f.hub.settings(), Settings::default());

    let mut wanted = Settings {
        worktrees_dir: Some("relative/path".into()),
        ..Default::default()
    };
    assert!(f.hub.save_settings(wanted.clone()).is_err());
    wanted.worktrees_dir = Some(root.join("elsewhere").to_string_lossy().into_owned());
    wanted.claude.model = Some(" sonnet ".into());
    wanted.claude.effort = Some("".into());
    let saved = f.hub.save_settings(wanted).unwrap();
    assert_eq!(saved.claude.model.as_deref(), Some("sonnet"));
    assert_eq!(saved.claude.effort, None);
    assert_eq!(Settings::load(&root.join("data")), saved);

    let a = new_dev(&f, true);
    assert_eq!(a.model.as_deref(), Some("sonnet"));
    assert!(Path::new(a.worktree.as_deref().unwrap()).starts_with(root.join("elsewhere")));
    f.hub.shutdown();
}

#[test]
fn the_requested_model_wins_and_reaches_the_agent() {
    let f = fixture();
    let fake = canonical(f.dir.path()).unwrap().join("fake-claude");
    script(&fake, "#!/bin/sh\necho \"$*\"\nstty -echo\nexec cat\n");
    let a = f
        .hub
        .create_agent(CreateAgent {
            project: f.repo.to_string_lossy().into_owned(),
            bot: Some("dev".into()),
            prompt: "Fix the login".into(),
            model: Some("opus".into()),
            effort: Some("high".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(a.model.as_deref(), Some("opus"));
    let screen = terminal(&f.hub, &a.id);
    wait_for("the arguments", || {
        contains(&screen, "--model=opus") && contains(&screen, "--effort=high")
    });
    f.hub.shutdown();
}

#[test]
fn a_worktree_can_start_from_another_branch() {
    let f = fixture();
    worktree::git(&f.repo, &["checkout", "-q", "-b", "release"]).unwrap();
    commit(&f.repo, "release.txt", "r\n");
    worktree::git(&f.repo, &["checkout", "-q", "main"]).unwrap();
    assert!(
        f.hub
            .branches(&f.repo.to_string_lossy())
            .all
            .contains(&"release".to_string())
    );

    let create = |base: &str| {
        f.hub.create_agent(CreateAgent {
            project: f.repo.to_string_lossy().into_owned(),
            prompt: "Patch it".into(),
            worktree: true,
            base_branch: Some(base.into()),
            ..Default::default()
        })
    };
    assert!(create("--force").is_err());
    let a = create("release").unwrap();
    assert_eq!(a.base_branch.as_deref(), Some("release"));
    assert!(
        Path::new(a.worktree.as_deref().unwrap())
            .join("release.txt")
            .exists()
    );
    f.hub.shutdown();
}

#[test]
fn a_pull_request_needs_commits_a_clean_tree_and_a_remote() {
    let f = fixture();
    let a = new_dev(&f, true);
    let tree = PathBuf::from(a.worktree.clone().unwrap());
    let open = || {
        f.hub
            .create_pr(&a.id, "Title", "", false)
            .unwrap_err()
            .to_string()
    };

    assert!(open().contains("no new commits"));
    std::fs::write(tree.join("b.txt"), "new\n").unwrap();
    assert!(open().contains("commit the changes"));
    commit(&tree, "b.txt", "new\n");
    assert!(open().contains("origin"));
    assert!(f.hub.create_pr(&a.id, "  ", "", false).is_err());

    let draft = f.hub.pr_draft(&a.id).unwrap();
    assert_eq!(draft.base, "main");
    // The agent's last message leads the body, and the startup timer can
    // replace it on a slow machine, so only the commit list is checked.
    assert!(draft.body.ends_with("- b.txt"), "{}", draft.body);
    f.hub.shutdown();
}

#[test]
fn a_codex_request_can_be_handed_to_the_terminal() {
    let f = fixture();
    let a = new_dev(&f, false);
    let hub = f.hub.clone();
    let id = a.id.clone();
    let hook =
        std::thread::spawn(move || hub.ask(&id, &request("Bash", json!({ "command": "ls" }))));
    wait_for("the question", || {
        f.hub.agent(&a.id).unwrap().question.is_some()
    });
    let q = f.hub.agent(&a.id).unwrap().question.unwrap();
    let release = Answer {
        question_id: q.id,
        release: true,
        ..Default::default()
    };
    f.hub.answer(&a.id, release).unwrap();
    assert!(hook.join().unwrap().is_none());
    let now = f.hub.agent(&a.id).unwrap();
    assert_eq!(now.state, AgentState::NeedsYou);
    assert!(now.question.is_none());
    f.hub.shutdown();
}

#[test]
fn a_late_codex_notify_does_not_end_a_new_turn() {
    let f = fixture();
    let a = new_dev(&f, false);
    f.hub.handle_hook(&a.id, &event("UserPromptSubmit"));
    f.hub.handle_hook(&a.id, &event("agent-turn-complete"));
    assert_eq!(f.hub.agent(&a.id).unwrap().state, AgentState::Working);
    f.hub.shutdown();
}

#[test]
fn spend_is_read_from_the_transcript_when_a_turn_ends() {
    let f = fixture();
    let a = new_dev(&f, false);
    let transcript = f.dir.path().join("session.jsonl");
    let answer = json!({"type": "assistant", "timestamp": "2026-12-14T10:00:00Z",
        "message": {"id": "m1", "model": "claude-opus-5-5", "usage": {"input_tokens": 1_000_000}}});
    std::fs::write(&transcript, format!("{answer}\n")).unwrap();
    f.hub.handle_hook(
        &a.id,
        &HookEvent {
            transcript_path: Some(transcript.to_string_lossy().into_owned()),
            ..event("Stop")
        },
    );
    wait_for("the spend", || f.hub.agent(&a.id).unwrap().total.usd == 4.0);

    // A price set by the user applies to what was already spent.
    let mut settings = f.hub.settings();
    let price = serde_json::from_value(json!({"input": 1.0, "output": 1.0})).unwrap();
    settings.prices.insert("claude-opus-5-5".into(), price);
    f.hub.save_settings(settings).unwrap();
    assert_eq!(f.hub.agent(&a.id).unwrap().total.usd, 1.0);

    f.hub.archive_agent(&a.id, false, false).unwrap();
    let report = f.hub.spend_report(None, None).unwrap();
    assert_eq!(report.total.usd, 1.0);
    assert_eq!(report.bots[0].name, "dev");
    assert!(report.tasks[0].archived);
    // The same spend, day by day: all on the 14th.
    assert_eq!(report.days.len(), 1);
    assert_eq!(report.days[0].name, "2026-12-14");
    assert_eq!(report.days[0].sum.usd, report.total.usd);
    let later = f.hub.spend_report(Some("2026-12-15T00"), None).unwrap();
    assert!(later.tasks.is_empty());
    assert!(later.days.is_empty());
    f.hub.shutdown();
}

#[test]
fn token_saving_picks_cheaper_choices_and_tighter_limits() {
    let f = fixture();
    let task = |saving: Option<bool>, model: Option<&str>| {
        f.hub.create_agent(CreateAgent {
            project: f.repo.to_string_lossy().into_owned(),
            bot: Some("dev".into()),
            prompt: "Fix the login".into(),
            model: model.map(Into::into),
            saving,
            ..Default::default()
        })
    };
    let normal = task(None, None).unwrap();
    assert!(!normal.saving && normal.model.is_none());
    let saver = task(Some(true), None).unwrap();
    assert_eq!(saver.model.as_deref(), Some("haiku"));
    assert_eq!(saver.effort.as_deref(), Some("low"));
    // What was asked for this task still wins.
    let asked = task(Some(true), Some("opus")).unwrap();
    assert_eq!(asked.model.as_deref(), Some("opus"));

    let mut settings = f.hub.settings();
    settings.saving.enabled = true;
    settings.saving.max_live_agents = 4;
    settings.saving.max_thread_messages = 2;
    f.hub.save_settings(settings).unwrap();
    let on = task(None, None).unwrap();
    assert!(on.saving);
    assert!(
        task(None, None)
            .unwrap_err()
            .to_string()
            .contains("limit of 4")
    );

    let note = |to: &str| SendRequest {
        to: format!("agent:{to}"),
        body: "hi".into(),
        ..Default::default()
    };
    f.hub.send(&normal.id, note(&saver.id)).unwrap();
    f.hub.send(&normal.id, note(&saver.id)).unwrap();
    let refused = f.hub.send(&normal.id, note(&saver.id)).unwrap_err();
    assert!(refused.to_string().contains("exceeded 2 messages"));
    f.hub.shutdown();
}

#[test]
fn a_race_keeps_only_the_picked_runner() {
    let f = fixture();
    let race = |count: usize, saving: bool| {
        f.hub.create_race(RaceRequest {
            project: f.repo.to_string_lossy().into_owned(),
            prompt: "Fix the login".into(),
            saving: Some(saving),
            runners: (0..count)
                .map(|_| Runner {
                    bot: Some("dev".into()),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
    };
    assert!(race(1, false).is_err());
    assert!(race(5, false).is_err());
    assert!(race(3, true).is_err());
    assert!(f.hub.agents().is_empty());

    let runners = race(3, false).unwrap();
    assert!(runners.iter().all(|a| a.race == runners[0].race));
    let branches: Vec<_> = runners.iter().map(|a| a.branch.clone().unwrap()).collect();
    assert_eq!(branches, [1, 2, 3].map(|n| format!("race/fix-login-{n}")));

    // A loser with work of its own is discarded all the same.
    let lost = PathBuf::from(runners[0].worktree.as_deref().unwrap());
    std::fs::write(lost.join("new.txt"), "x\n").unwrap();
    f.hub.pick_race(&runners[1].id).unwrap();
    let left = f.hub.agents();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].id, runners[1].id);
    assert!(!lost.exists());
    assert!(Path::new(runners[1].worktree.as_deref().unwrap()).exists());
    assert_eq!(f.hub.archived().unwrap().len(), 2);
    f.hub.shutdown();
}

fn coordinator(f: &Fixture, saving: bool) -> Agent {
    let lead = f
        .hub
        .create_agent(CreateAgent {
            project: f.repo.to_string_lossy().into_owned(),
            prompt: "Ship the feature".into(),
            coordinator: true,
            saving: Some(saving),
            ..Default::default()
        })
        .unwrap();
    f.hub.handle_hook(&lead.id, &event("SessionStart"));
    lead
}

/// Starts a worker and returns it, as `orpheus worker start` would.
fn start_worker(f: &Fixture, lead: &str, new_worktree: bool) -> anyhow::Result<Agent> {
    let text = f.hub.worker(
        lead,
        WorkerRequest::Start {
            spec: "Write the tests".into(),
            agent: None,
            new_worktree,
            name: None,
            model: None,
            effort: None,
        },
    )?;
    let id = text.split_whitespace().next().unwrap();
    f.hub.agent(id.trim_start_matches("worker:"))
}

fn done(f: &Fixture, worker: &str) -> anyhow::Result<String> {
    let body = "Tests written".into();
    let outcome = "succeeded".parse().unwrap();
    f.hub.worker(worker, WorkerRequest::Done { outcome, body })
}

fn received(f: &Fixture, to: &str) -> Vec<MessageKind> {
    let messages = f.hub.messages().unwrap();
    let mine = messages.iter().filter(|m| m.to_agent == to);
    mine.map(|m| m.kind).collect()
}

#[test]
fn a_worker_report_wakes_its_coordinator() {
    let f = fixture();
    let lead = coordinator(&f, false);
    let screen = terminal(&f.hub, &lead.id);
    let worker = start_worker(&f, &lead.id, true).unwrap();
    assert_eq!(worker.parent.as_deref(), Some(lead.id.as_str()));
    assert_eq!(worker.title, "Write the tests");
    assert!(worker.worktree.is_some());
    assert_eq!(worker.base_branch.as_deref(), Some("main"));
    // A worker runs on its own default model, not the coordinator's.
    assert_eq!(worker.model.as_deref(), Some("sonnet"));
    assert_eq!(lead.model, None);
    let near = start_worker(&f, &lead.id, false).unwrap();
    assert_eq!((near.worktree, near.cwd), (None, lead.cwd.clone()));

    done(&f, &worker.id).unwrap();
    assert!(done(&f, &worker.id).is_err(), "only once");
    assert!(done(&f, &lead.id).is_err(), "not a worker");
    // Queued while the coordinator is busy, delivered when its turn ends.
    assert!(!contains(&screen, "worker_done"));
    f.hub.handle_hook(&lead.id, &event("Stop"));
    wait_for("the report", || contains(&screen, "Tests written"));
    assert!(contains(&screen, "succeeded"));

    // More work opens the report again.
    let send = WorkerRequest::Send {
        id: worker.id.clone(),
        body: "One more case".into(),
    };
    f.hub.worker(&lead.id, send).unwrap();
    assert!(f.hub.agent(&worker.id).unwrap().report.is_none());
    done(&f, &worker.id).unwrap();

    let other = new_dev(&f, false);
    let diff = WorkerRequest::Diff {
        id: worker.id,
        full: false,
        paths: vec![],
    };
    assert!(f.hub.worker(&other.id, diff).is_err(), "not its worker");
    f.hub.shutdown();
}

#[test]
fn reports_that_piled_up_reach_the_coordinator_in_one_turn() {
    let f = fixture();
    let lead = coordinator(&f, false);
    let screen = terminal(&f.hub, &lead.id);
    let first = start_worker(&f, &lead.id, false).unwrap();
    let second = start_worker(&f, &lead.id, false).unwrap();
    for (worker, body) in [(&first, "First report"), (&second, "Second report")] {
        let request = WorkerRequest::Done {
            outcome: "succeeded".parse().unwrap(),
            body: body.into(),
        };
        f.hub.worker(&worker.id, request).unwrap();
    }
    // One Stop is one turn ending: both reports must be in what it delivers.
    f.hub.handle_hook(&lead.id, &event("Stop"));
    wait_for("both reports", || {
        contains(&screen, "First report") && contains(&screen, "Second report")
    });
    f.hub.shutdown();
}

#[test]
fn a_silent_worker_is_reminded_and_then_escalated() {
    let f = fixture();
    let lead = coordinator(&f, false);
    let worker = start_worker(&f, &lead.id, false).unwrap();
    let screen = terminal(&f.hub, &worker.id);
    f.hub.handle_hook(&worker.id, &event("SessionStart"));
    f.hub.handle_hook(&worker.id, &event("Stop"));
    wait_for("the reminder", || contains(&screen, "without reporting"));
    assert!(received(&f, &lead.id).is_empty());
    f.hub.handle_hook(&worker.id, &event("Stop"));
    assert_eq!(received(&f, &lead.id), [MessageKind::Escalation]);
    f.hub.handle_hook(&worker.id, &event("Stop"));
    assert_eq!(received(&f, &lead.id).len(), 1);
    f.hub.shutdown();
}

#[test]
fn an_exit_is_escalated_and_stopping_the_coordinator_stops_the_workers() {
    let f = fixture();
    let lead = coordinator(&f, false);
    let exited = |id: &str| f.hub.agent(id).unwrap().state == AgentState::Exited;
    let lost = start_worker(&f, &lead.id, false).unwrap();
    f.hub.kill_agent(&lost.id);
    wait_for("the escalation", || {
        received(&f, &lead.id) == [MessageKind::Escalation]
    });

    let other = start_worker(&f, &lead.id, false).unwrap();
    f.hub.kill_agent(&lead.id);
    wait_for("both exits", || exited(&lead.id) && exited(&other.id));
    assert_eq!(received(&f, &lead.id).len(), 1, "no news of its own stop");
    f.hub.shutdown();
}

#[test]
fn workers_are_limited_in_number_and_depth() {
    let f = fixture();
    let lead = coordinator(&f, false);
    let first = start_worker(&f, &lead.id, false).unwrap();
    let helper = start_worker(&f, &first.id, false).unwrap();
    assert!(start_worker(&f, &helper.id, false).is_err(), "too deep");
    for _ in 0..3 {
        start_worker(&f, &lead.id, false).unwrap();
    }
    assert!(start_worker(&f, &lead.id, false).is_err(), "four at work");
    // A report frees a place.
    done(&f, &first.id).unwrap();
    start_worker(&f, &lead.id, false).unwrap();
    f.hub.shutdown();

    let f = fixture();
    let lead = coordinator(&f, true);
    let first = start_worker(&f, &lead.id, false).unwrap();
    assert!(first.saving);
    assert!(start_worker(&f, &first.id, false).is_err(), "no helpers");
    start_worker(&f, &lead.id, false).unwrap();
    assert!(start_worker(&f, &lead.id, false).is_err(), "two at work");
    f.hub.shutdown();
}

fn until(what: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !what() {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_worktree_is_prepared_once_its_commands_are_trusted() {
    let f = fixture();
    std::fs::write(f.repo.join(".gitignore"), "deps/\n.env\n").unwrap();
    worktree::git(&f.repo, &["add", ".gitignore"]).unwrap();
    worktree::git(&f.repo, &["commit", "-q", "-m", "ignore"]).unwrap();
    std::fs::create_dir(f.repo.join("deps")).unwrap();
    std::fs::write(f.repo.join("deps/lib"), "lib").unwrap();
    std::fs::write(f.repo.join(".env"), "KEY=1").unwrap();
    let marker = f.dir.path().join("archived");
    std::fs::write(
        f.repo.join(".orpheus.toml"),
        format!(
            "setup = \"echo preparing; touch .env.done\"\narchive = \"touch {}\"\nshared = [\"deps\"]\ncopy = [\".env\"]\n",
            sh_path(&marker)
        ),
    )
    .unwrap();
    let project = f.repo.to_string_lossy().into_owned();
    let request = || CreateAgent {
        project: project.clone(),
        prompt: "do it".into(),
        worktree: true,
        ..Default::default()
    };

    let refused = f.hub.create_agent(request()).unwrap_err();
    assert!(refused.to_string().contains("not trusted"));
    assert!(f.hub.agents().is_empty());
    let asked = f.hub.project_setup(&project).unwrap();
    assert!(!asked.trusted);
    f.hub.trust_project(&project, &asked.commands).unwrap();

    let agent = f.hub.create_agent(request()).unwrap();
    let tree = PathBuf::from(&agent.cwd);
    assert_eq!(
        std::fs::read_to_string(tree.join("deps/lib")).unwrap(),
        "lib"
    );
    assert_eq!(std::fs::read_to_string(tree.join(".env")).unwrap(), "KEY=1");
    assert!(agent.setup.is_some());
    assert!(f.hub.instruct(&agent.id, "too early").is_err());
    let seen = terminal(&f.hub, &agent.id);
    until(|| String::from_utf8_lossy(&seen.lock().unwrap()).contains("preparing"));
    until(|| tree.join(".env.done").exists());
    f.hub.setup_status(&agent.id, Some(0));
    assert!(f.hub.agent(&agent.id).unwrap().setup.is_none());

    // The link is ignored even though the pattern names a folder.
    std::fs::remove_file(tree.join(".env.done")).unwrap();
    assert!(worktree::uncommitted(&tree).unwrap().is_empty());
    f.hub.archive_agent(&agent.id, true, false).unwrap();
    assert!(marker.exists() && !tree.exists());
    // Removing the worktree leaves the main checkout alone.
    assert!(f.repo.join("deps/lib").exists());
}

#[test]
fn a_failed_setup_shows_on_the_card_and_stops_with_the_agent() {
    let f = fixture();
    let child = f.dir.path().join("child");
    std::fs::write(
        f.repo.join(".orpheus.toml"),
        format!(
            "setup = \"sleep 30 & echo $! > {0}; wait\"\n",
            sh_path(&child)
        ),
    )
    .unwrap();
    let project = f.repo.to_string_lossy().into_owned();
    let asked = f.hub.project_setup(&project).unwrap();
    f.hub.trust_project(&project, &asked.commands).unwrap();
    let agent = f
        .hub
        .create_agent(CreateAgent {
            project,
            prompt: "do it".into(),
            worktree: true,
            ..Default::default()
        })
        .unwrap();

    f.hub.setup_status(&agent.id, Some(3));
    let card = f.hub.agent(&agent.id).unwrap();
    assert_eq!(card.state, AgentState::NeedsYou);
    assert!(card.last_message.contains("exit 3"));

    until(|| std::fs::read_to_string(&child).is_ok_and(|s| s.ends_with('\n')));
    #[cfg_attr(windows, allow(unused_variables))]
    let pid = std::fs::read_to_string(&child).unwrap();
    f.hub.kill_agent(&agent.id);
    // Gone, or a zombie waiting to be reaped. `ps` also works on macOS.
    #[cfg(unix)]
    until(|| {
        let ps = std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", pid.trim()])
            .output()
            .unwrap();
        !ps.status.success() || ps.stdout.trim_ascii_start().starts_with(b"Z")
    });
}

#[test]
fn pull_request_feedback_goes_to_the_agent_and_resumes_it() {
    let f = fixture();
    let root = canonical(f.dir.path()).unwrap();
    // Also prints the arguments, to see what a resume was started with.
    script(
        &root.join("fake-claude"),
        "#!/bin/sh\nprintf '%s\\n' \"$@\"\nstty -echo\nexec cat\n",
    );
    script(
        &root.join("gh"),
        r#"#!/bin/sh
case "$1 $2" in
"pr view") echo '{"number":7,"url":"https://x","state":"OPEN","headRefOid":"abc","statusCheckRollup":[{"name":"test","status":"COMPLETED","conclusion":"FAILURE","detailsUrl":"https://github.com/o/r/actions/runs/1/job/2"}]}' ;;
"api graphql") echo '{"data":{"repository":{"pullRequest":{"reviews":{"nodes":[{"databaseId":9,"body":"Add a test","authorAssociation":"OWNER","author":{"login":"ana"}}]}}}}}' ;;
"run view") printf 'test\tRun\tassertion exploded\n' ;;
esac
"#,
    );
    let agent = f
        .hub
        .create_agent(CreateAgent {
            project: f.repo.to_string_lossy().into_owned(),
            prompt: "do it".into(),
            worktree: true,
            ..Default::default()
        })
        .unwrap();
    let pr = f.hub.pr_status(&agent.id).unwrap().unwrap();
    let keys = [pr.checks[0].key.clone(), pr.comments[0].key.clone()];
    assert!(f.hub.send_pr_feedback(&agent.id, &[]).is_err());

    let seen = terminal(&f.hub, &agent.id);
    let shows = |seen: &Arc<Mutex<Vec<u8>>>, what: &str| {
        String::from_utf8_lossy(&seen.lock().unwrap()).contains(what)
    };
    f.hub.send_pr_feedback(&agent.id, &keys[..1]).unwrap();
    until(|| shows(&seen, "assertion exploded"));
    assert!(!shows(&seen, "Add a test"));
    let pr = f.hub.pr_status(&agent.id).unwrap().unwrap();
    assert!(pr.checks[0].sent && !pr.comments[0].sent);

    f.hub.handle_hook(
        &agent.id,
        &HookEvent {
            session_id: Some("s1".into()),
            ..event("Stop")
        },
    );
    f.hub.kill_agent(&agent.id);
    until(|| f.hub.agent(&agent.id).unwrap().state == AgentState::Exited);
    f.hub.send_pr_feedback(&agent.id, &keys[1..]).unwrap();
    let seen = terminal(&f.hub, &agent.id);
    until(|| shows(&seen, "--resume=s1") && shows(&seen, "Add a test"));
    assert!(f.hub.pr_status(&agent.id).unwrap().unwrap().comments[0].sent);
}

#[test]
fn a_task_from_an_issue_names_the_branch_and_closes_it() {
    let f = fixture();
    let agent = f
        .hub
        .create_agent(CreateAgent {
            project: f.repo.to_string_lossy().into_owned(),
            prompt: "#12 Fix the login\n\nIt fails.".into(),
            worktree: true,
            issue: Some(IssueRef {
                number: 12,
                url: "https://x/issues/12".into(),
            }),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(agent.branch.as_deref(), Some("issue-12-fix-the-login"));
    let draft = f.hub.pr_draft(&agent.id).unwrap();
    assert!(draft.body.ends_with("Closes #12"));
}

#[test]
fn an_automation_waits_while_its_plan_is_nearly_used_up() {
    let reset = orpheus_core::now_ms() + 3_600_000;
    let f = fixture_with(|data| {
        let usage = format!(
            r#"[{{"provider":"claude","windows":[{{"label":"5-hour","used_percent":97.0,"resets_at":{reset}}}],"updated_at":1}}]"#
        );
        std::fs::write(data.join("usage.json"), usage).unwrap();
    });
    let saved = f
        .hub
        .save_automation(Automation {
            name: "Nightly".into(),
            project: f.repo.to_string_lossy().into_owned(),
            prompt: "look around".into(),
            schedule: "cron * * * * *".into(),
            enabled: true,
            ..Default::default()
        })
        .unwrap();
    f.hub.run_due_automations(saved.since + 61_000);
    let runs = f.hub.automation_runs(&saved.id).unwrap();
    assert_eq!(runs[0].status, RunStatus::SkippedPlan);
    assert_eq!(runs[0].detail, "5-hour at 97%");
    assert!(f.hub.agents().is_empty());

    // Asking for it by hand is a choice, and still works.
    let run = f.hub.run_automation(&saved.id).unwrap();
    assert_eq!(run.status, RunStatus::Ran);
    f.hub.shutdown();
}

#[test]
fn an_automation_runs_when_due_unless_the_precheck_fails() {
    let f = fixture();
    let draft = Automation {
        name: "Bump deps".into(),
        project: f.repo.to_string_lossy().into_owned(),
        prompt: "bump the dependencies".into(),
        schedule: "cron * * * * *".into(),
        precheck: Some("test -f go".into()),
        worktree: true,
        enabled: true,
        ..Default::default()
    };
    let saved = f.hub.save_automation(draft).unwrap();
    let soon = saved.since + 61_000;
    let runs = || f.hub.automation_runs(&saved.id).unwrap();

    // Not due yet.
    f.hub.run_due_automations(saved.since);
    assert!(runs().is_empty());

    f.hub.run_due_automations(soon);
    assert_eq!(runs()[0].status, RunStatus::SkippedPrecheck);
    assert!(f.hub.agents().is_empty());

    std::fs::write(f.repo.join("go"), "").unwrap();
    let run = f.hub.run_automation(&saved.id).unwrap();
    assert_eq!(run.status, RunStatus::Ran);
    let agent = f.hub.agent(run.agent.as_deref().unwrap()).unwrap();
    assert_eq!(agent.automation.as_deref(), Some("Bump deps"));
    assert!(agent.branch.unwrap().starts_with("auto/bump-deps-"));

    // Still at work, so the next one waits.
    let again = f.hub.run_automation(&saved.id).unwrap();
    assert_eq!(again.status, RunStatus::SkippedRunning);
    // Finished: it makes room for the next.
    f.hub.handle_hook(&agent.id, &event("Stop"));
    let next = f.hub.run_automation(&saved.id).unwrap();
    assert_eq!(next.status, RunStatus::Ran);
    assert_eq!(f.hub.agent(&agent.id).unwrap().state, AgentState::Exited);

    f.hub.delete_automation(&saved.id).unwrap();
    assert!(f.hub.automations().unwrap().is_empty());
}

#[test]
fn auto_fix_sends_each_new_failure_and_gives_up_after_three() {
    let f = fixture();
    let root = canonical(f.dir.path()).unwrap();
    let head = root.join("head");
    std::fs::write(&head, "a").unwrap();
    script(
        &root.join("gh"),
        &format!(
            r#"#!/bin/sh
case "$1 $2" in
"pr view") [ -f {0} ] || {{ echo 'no pull requests found for branch' >&2; exit 1; }}
  echo '{{"number":7,"url":"u","state":"OPEN","headRefOid":"'$(cat {0})'","statusCheckRollup":[{{"name":"test","conclusion":"FAILURE"}}]}}' ;;
"api graphql") echo '{{}}' ;;
esac
"#,
            sh_path(&head)
        ),
    );
    let agent = f
        .hub
        .create_agent(CreateAgent {
            project: f.repo.to_string_lossy().into_owned(),
            prompt: "do it".into(),
            worktree: true,
            auto_fix: Some(true),
            ..Default::default()
        })
        .unwrap();
    let card = || f.hub.agent(&agent.id).unwrap();
    let round = |commit: &str| {
        std::fs::write(&head, commit).unwrap();
        // The turn ends, and the agent is free again.
        f.hub.handle_hook(&agent.id, &event("Stop"));
        f.hub.run_auto_fix();
    };

    round("a");
    assert_eq!((card().auto_rounds, card().pr_sent.len()), (1, 1));
    round("a");
    assert_eq!(card().auto_rounds, 1);
    round("b");
    round("c");
    assert_eq!(card().auto_rounds, 3);
    round("d");
    assert!(!card().auto_fix);
    assert!(card().last_message.contains("stopped after 3"));

    // A merged or closed pull request turns it off.
    f.hub.set_auto_fix(&agent.id, true).unwrap();
    round("d");
    std::fs::remove_file(&head).unwrap();
    f.hub.handle_hook(&agent.id, &event("Stop"));
    f.hub.run_auto_fix();
    assert!(!card().auto_fix);
}

#[test]
fn a_coordinator_hears_once_about_a_worker_that_waits_too_long() {
    let f = fixture();
    let lead = f
        .hub
        .create_agent(CreateAgent {
            project: f.repo.to_string_lossy().into_owned(),
            prompt: "split it".into(),
            coordinator: true,
            ..Default::default()
        })
        .unwrap();
    f.hub
        .worker(
            &lead.id,
            WorkerRequest::Start {
                spec: "part one".into(),
                agent: None,
                new_worktree: false,
                name: None,
                model: None,
                effort: None,
            },
        )
        .unwrap();
    let worker = f
        .hub
        .agents()
        .into_iter()
        .find(|a| a.parent.is_some())
        .unwrap();
    f.hub.handle_hook(
        &worker.id,
        &HookEvent {
            notification_type: Some("permission_prompt".into()),
            ..event("Notification")
        },
    );
    assert_eq!(f.hub.agent(&worker.id).unwrap().state, AgentState::NeedsYou);
    let escalations = || {
        f.hub
            .messages()
            .unwrap()
            .iter()
            .filter(|m| m.kind == MessageKind::Escalation)
            .count()
    };
    let later = f.hub.agent(&worker.id).unwrap().state_since + 11 * 60_000;
    f.hub.check_stuck_workers(later - 2 * 60_000);
    assert_eq!(escalations(), 0);
    f.hub.check_stuck_workers(later);
    f.hub.check_stuck_workers(later + 60_000);
    assert_eq!(escalations(), 1);
}

fn alive(pid: &str) -> bool {
    std::process::Command::new("sh")
        .args(["-c", &format!("kill -0 {pid} 2>/dev/null")])
        .status()
        .unwrap()
        .success()
}

/// Runs something long in the terminal and returns its pid.
fn long_command(hub: &Arc<Hub>, id: &str) -> String {
    let screen = terminal(hub, id);
    hub.input(id, "sh -c 'echo pid=$$.; exec sleep 300'\r")
        .unwrap();
    let mut pid = None;
    wait_for("the pid", || {
        let text = String::from_utf8_lossy(&screen.lock().unwrap()).into_owned();
        pid = text.split("pid=").find_map(|rest| {
            let (digits, _) = rest.split_once('.')?;
            digits.parse::<u32>().ok().map(|n| n.to_string())
        });
        pid.is_some()
    });
    pid.unwrap()
}

#[test]
fn project_terminals_are_shells_apart_from_the_agents() {
    let f = fixture();
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    f.hub.subscribe(move |e| sink.lock().unwrap().push(e));
    let closed = |id: &str| {
        let events = events.lock().unwrap();
        events
            .iter()
            .filter(|e| matches!(e, HubEvent::TerminalClosed { id: gone } if gone == id))
            .count()
    };
    let project = f.repo.to_string_lossy().into_owned();

    let one = f.hub.open_terminal(&project).unwrap();
    let two = f.hub.open_terminal(&project).unwrap();
    assert_eq!((&*one.name, &*two.name), ("Terminal 1", "Terminal 2"));
    let elsewhere = f.dir.path().canonicalize().unwrap();
    let other = f.hub.open_terminal(&elsewhere.to_string_lossy()).unwrap();
    assert_eq!(other.name, "Terminal 1");
    assert!(f.hub.open_terminal("/no/such/folder").is_err());

    // Each is a shell at the root of its project, with no identity. A marker file
    // tells the folder: Git Bash writes a Windows path its own way.
    std::fs::write(f.repo.join("at-root"), "").unwrap();
    let (first, second) = (terminal(&f.hub, &one.id), terminal(&f.hub, &two.id));
    f.hub
        .input(
            &one.id,
            "test -f at-root && echo \"root:[$ORPHEUS_TOKEN$ORPHEUS_AGENT_ID]\"\r",
        )
        .unwrap();
    wait_for("the folder", || contains(&first, "root:[]"));
    assert!(!contains(&second, "root:"));
    f.hub.resize(&one.id, 90, 20).unwrap();

    // They are not agents and leave the limit alone.
    assert!(f.hub.agents().is_empty());
    assert_eq!((f.hub.running(), f.hub.terminals().len()), (0, 3));
    let mut settings = f.hub.settings();
    settings.saving.enabled = true;
    settings.saving.max_live_agents = 1;
    f.hub.save_settings(settings).unwrap();
    new_dev(&f, false);

    // An exit takes it off the list, and its number is free again.
    f.hub.input(&one.id, "exit\r").unwrap();
    wait_for("the exit", || closed(&one.id) == 1);
    assert_eq!(f.hub.terminals().len(), 2);
    assert!(f.hub.attach(&one.id, Box::new(|_| {})).is_err());
    let again = f.hub.open_terminal(&project).unwrap();
    assert_eq!(again.name, "Terminal 1");

    // Closing ends what was running, and says so once.
    let pid = long_command(&f.hub, &again.id);
    assert!(alive(&pid));
    f.hub.close_terminal(&again.id);
    wait_for("the command to end", || !alive(&pid));
    f.hub.close_terminal(&again.id);
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(closed(&again.id), 1);

    let pid = long_command(&f.hub, &two.id);
    f.hub.shutdown();
    wait_for("the terminals to end", || {
        f.hub.terminals().is_empty() && !alive(&pid)
    });
    assert!(f.hub.open_terminal(&project).is_err());
}

#[test]
fn a_project_can_be_taken_off_the_list_without_touching_its_folder() {
    let f = fixture();
    let root = f.hub.add_project(&f.repo.to_string_lossy()).unwrap();
    assert!(f.hub.projects().unwrap().contains(&root));
    f.hub.open_terminal(&root).unwrap();
    f.hub.remove_project(&root).unwrap();
    assert!(!f.hub.projects().unwrap().contains(&root));
    assert!(f.hub.terminals().is_empty());
    assert!(f.repo.is_dir());
    // Removing what is not there is not an error.
    f.hub.remove_project(&root).unwrap();
}
