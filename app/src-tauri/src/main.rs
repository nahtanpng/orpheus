#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
#[cfg(windows)]
mod console;
mod editor;
mod env;
mod i18n;
mod tray;
mod update;

use std::collections::HashMap;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use orpheus_core::client::Client;
use orpheus_core::daemon;
use orpheus_core::launch::Programs;
use orpheus_core::platform;
use orpheus_core::settings::Settings;
use orpheus_core::{Agent, AgentState, Config, HubEvent};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use commands::Daemon;

fn main() {
    // The same executable is the CLI the agents call (`orpheus-app cli …`) and
    // the background process that runs them (`orpheus-app daemon`).
    let mut args: Vec<_> = std::env::args_os().collect();
    if args.get(1).is_some_and(|a| a == "cli") {
        #[cfg(windows)]
        console::attach_to_parent();
        args.remove(1);
        std::process::exit(orpheus_cli::run(args));
    }
    if args.get(1).is_some_and(|a| a == "daemon") {
        env::prepare_daemon();
        if let Err(e) = config().and_then(daemon::serve) {
            eprintln!("orpheus daemon: {e:#}");
            std::process::exit(1);
        }
        return;
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(update::Pending::default())
        .invoke_handler(tauri::generate_handler![
            commands::rpc,
            commands::daemon_outdated,
            commands::git_bash_missing,
            commands::open_url,
            commands::pty_attach,
            commands::pty_detach,
            commands::pty_input,
            commands::save_attachment,
            editor::detect_editors,
            editor::open_in_editor,
            editor::editor_status,
            editor::editor_install,
            editor::editor_uninstall,
            editor::editor_start,
            editor::editor_stop,
            update::update_ready,
            update::install_update,
        ])
        .setup(|app| {
            let data_dir = config()?.data_dir;
            let (client, outdated) = connect(&data_dir)?;
            // Subscribed before the window loads, so no event is lost.
            let events = client.events()?;
            app.manage(Daemon::new(client, outdated, data_dir.clone()));
            let editors = editor::Editors::new(&data_dir);
            editors.reap();
            app.manage(editors);
            let tray = tray::create(app.handle());
            forward_events(app.handle().clone(), data_dir, events, tray);
            update::watch(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to start Orpheus")
        .run(|app, event| {
            // The web editors belong to the app, unlike the agents.
            if let tauri::RunEvent::Exit = event
                && let Some(editors) = app.try_state::<editor::Editors>()
            {
                editors.stop_all();
            }
        });
}

/// `ORPHEUS_HOME` keeps everything inside a single folder, for tests.
fn config() -> Result<Config> {
    let (data_dir, root) = match std::env::var_os("ORPHEUS_HOME") {
        Some(dir) => (PathBuf::from(&dir).join("data"), PathBuf::from(dir)),
        None => {
            let home = platform::home_dir().context("cannot find the home folder")?;
            (platform::default_data_dir(&home), home.join(".orpheus"))
        }
    };
    let exe = std::env::current_exe()?.to_string_lossy().into_owned();
    Ok(Config {
        data_dir,
        bots_dir: root.join("bots"),
        worktrees_dir: root.join("worktrees"),
        cli_command: vec![exe, "cli".into()],
        programs: Programs::default(),
    })
}

/// Returns a client for the daemon, starting one if needed. The flag says the
/// daemon is from another build but has agents or terminals running, so it was left alone.
fn connect(data_dir: &Path) -> Result<(Client, bool)> {
    let client = Client::new(data_dir);
    if let Ok(hello) = client.call("hello", Value::Null) {
        if hello["build"] == daemon::build_id() {
            return Ok((client, false));
        }
        if hello["running"] != 0 {
            return Ok((client, true));
        }
        client.call("shutdown", Value::Null)?;
    }
    let start = Instant::now();
    let mut spawned: Option<Instant> = None;
    while start.elapsed() < Duration::from_secs(8) {
        // Retried: an old daemon may still hold the lock for a moment.
        if spawned.is_none_or(|at| at.elapsed() > Duration::from_secs(1)) {
            spawn_daemon(data_dir)?;
            spawned = Some(Instant::now());
        }
        std::thread::sleep(Duration::from_millis(50));
        if client.call("hello", Value::Null).is_ok() {
            return Ok((client, false));
        }
    }
    anyhow::bail!(
        "the Orpheus daemon did not start; see {}",
        data_dir.join("daemon.log").display()
    )
}

/// In its own session, so it outlives the app and its terminal.
fn spawn_daemon(data_dir: &Path) -> Result<()> {
    std::fs::create_dir_all(data_dir)?;
    let log = std::fs::File::options()
        .create(true)
        .append(true)
        .open(data_dir.join("daemon.log"))?;
    // From the AppImage file, so the daemon has a mount of its own that stays
    // after the app closes or is updated.
    let program = match env::appimage() {
        Some(file) => file,
        None => std::env::current_exe()?,
    };
    let mut command = Command::new(program);
    command
        .arg("daemon")
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    // SAFETY: `setsid` is async-signal-safe and touches no memory of the parent.
    #[cfg(unix)]
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(
            platform::DETACHED_PROCESS
                | platform::CREATE_NEW_PROCESS_GROUP
                | platform::CREATE_NO_WINDOW,
        );
    }
    let mut child = command.spawn().context("starting the Orpheus daemon")?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn forward_events(
    app: AppHandle,
    data_dir: PathBuf,
    events: impl Iterator<Item = HubEvent> + Send + 'static,
    tray: Option<tray::Tray>,
) {
    std::thread::spawn(move || {
        let mut states = HashMap::<String, AgentState>::new();
        let mut settings = seed(&app, &mut states, tray.as_ref());
        let mut events: Box<dyn Iterator<Item = HubEvent>> = Box::new(events);
        loop {
            for event in events {
                if let HubEvent::Settings { settings: saved } = &event {
                    settings = (**saved).clone();
                    if let Some(tray) = &tray {
                        tray.set_language(&app, settings.language);
                    }
                }
                notify(&app, &mut states, &settings, &event);
                if let Some(tray) = &tray {
                    tray.update(&app, &event);
                }
                let _ = app.emit("hub://event", &event);
            }
            // The daemon went away: unless that was the plan, start another one.
            events = loop {
                std::thread::sleep(Duration::from_secs(1));
                if app.state::<Daemon>().quitting.load(Ordering::SeqCst) {
                    return;
                }
                match connect(&data_dir).and_then(|(client, _)| client.events()) {
                    Ok(events) => break Box::new(events),
                    Err(e) => eprintln!("orpheus: {e:#}"),
                }
            };
            states.clear();
            settings = seed(&app, &mut states, tray.as_ref());
            let _ = app.emit("hub://reset", ());
        }
    });
}

/// Agents that already existed when the app connected: the tray shows the ones
/// waiting, without notifying again. Returns the user's settings.
fn seed(
    app: &AppHandle,
    states: &mut HashMap<String, AgentState>,
    tray: Option<&tray::Tray>,
) -> Settings {
    let client = &app.state::<Daemon>().client;
    let settings = client
        .call("get_settings", Value::Null)
        .and_then(|s| Ok(serde_json::from_value::<Settings>(s)?))
        .unwrap_or_default();
    if let Some(tray) = tray {
        tray.set_language(app, settings.language);
    }
    let agents = client
        .call("list_agents", Value::Null)
        .and_then(|list| Ok(serde_json::from_value::<Vec<Agent>>(list)?));
    for agent in agents.unwrap_or_default() {
        states.insert(agent.id.clone(), agent.state);
        if let Some(tray) = tray {
            let event = HubEvent::Agent {
                agent: Box::new(agent),
            };
            tray.update(app, &event);
        }
    }
    settings
}

fn notify(
    app: &AppHandle,
    states: &mut HashMap<String, AgentState>,
    settings: &Settings,
    event: &HubEvent,
) {
    let HubEvent::Agent { agent } = event else {
        return;
    };
    let before = states.insert(agent.id.clone(), agent.state);
    if before == Some(agent.state) {
        return;
    }
    let texts = i18n::texts(settings.language);
    let what = match agent.state {
        AgentState::NeedsYou if settings.notifications.needs_you => texts.needs_you,
        AgentState::Done if settings.notifications.done => texts.done,
        _ => return,
    };
    let who = agent.bot.as_deref().unwrap_or(texts.agent);
    let _ = app
        .notification()
        .builder()
        .title(format!("{who} {what}"))
        .body(&agent.title)
        .show();
}
