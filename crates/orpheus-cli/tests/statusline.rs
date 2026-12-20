//! Claude's status line, run through the real CLI from inside an agent.

use std::time::{Duration, Instant};

use orpheus_core::launch::Programs;
use orpheus_core::platform::canonical;
use orpheus_core::test_support::{script, sh_path, shell, true_program};
use orpheus_core::{AgentKind, Config, CreateAgent, Hub};

#[test]
fn reports_the_plan_limits_and_context_and_still_draws_the_users_line() {
    let dir = tempfile::tempdir().unwrap();
    let root = canonical(dir.path()).unwrap();
    let project = root.join("project");
    std::fs::create_dir_all(project.join(".claude")).unwrap();
    std::fs::write(
        project.join(".claude/settings.json"),
        r#"{"statusLine":{"type":"command","command":"printf 'mine: '; cat"}}"#,
    )
    .unwrap();

    // Stands in for Claude Code running the status line.
    let input = format!(
        r#"{{"workspace":{{"project_dir":"{}"}},"rate_limits":{{"five_hour":{{"used_percentage":82,"resets_at":2000}}}},"context_window":{{"used_percentage":71.4}}}}"#,
        sh_path(&project)
    );
    let drawn = root.join("drawn");
    let fake = root.join("fake-claude");
    script(
        &fake,
        &format!(
            "#!/bin/sh\nprintf %s '{input}' | orpheus statusline > {}\nexec cat\n",
            sh_path(&drawn)
        ),
    );

    let data_dir = root.join("data");
    let hub = Hub::start(Config {
        data_dir: data_dir.clone(),
        bots_dir: root.join("bots"),
        worktrees_dir: root.join("worktrees"),
        cli_command: vec![env!("CARGO_BIN_EXE_orpheus").into()],
        programs: Programs {
            claude: fake.to_string_lossy().into_owned(),
            codex: true_program(),
            shell: shell(),
            gh: true_program(),
            ..Programs::default()
        },
    })
    .unwrap();
    let agent = hub
        .create_agent(CreateAgent {
            project: project.to_string_lossy().into_owned(),
            kind: Some(AgentKind::Claude),
            ..Default::default()
        })
        .unwrap();

    let expected = format!("mine: {input}");
    let deadline = Instant::now() + Duration::from_secs(10);
    while hub.usage().is_empty()
        || hub.agent(&agent.id).unwrap().context_percent.is_none()
        || std::fs::read_to_string(&drawn).unwrap_or_default() != expected
    {
        assert!(Instant::now() < deadline, "timed out");
        std::thread::sleep(Duration::from_millis(20));
    }
    let usage = &hub.usage()[0];
    assert_eq!(usage.provider, AgentKind::Claude);
    assert_eq!(usage.windows[0].used_percent, 82.0);
    assert_eq!(usage.windows[0].resets_at, Some(2_000_000));
    assert!(data_dir.join("usage.json").is_file());
    assert_eq!(hub.agent(&agent.id).unwrap().context_percent, Some(71));
    hub.kill_agent(&agent.id);
}
