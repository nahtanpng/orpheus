//! Tray icon: the lyre string lights up and the menu lists who is waiting.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use orpheus_core::{AgentState, HubEvent};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{TrayIcon, TrayIconBuilder};
use tauri::{AppHandle, Emitter, Manager};

use orpheus_core::settings::Language;

use crate::commands::Daemon;
use crate::i18n::{self, Texts};

const REST: &[u8] = include_bytes!("../icons/tray/rest.png");
const LIT: &[u8] = include_bytes!("../icons/tray/lit.png");

/// Who is waiting, by agent id: the bot, if there is one, and the task's title.
type Waiting = BTreeMap<String, (Option<String>, String)>;

pub struct Tray {
    icon: TrayIcon,
    waiting: Mutex<Waiting>,
    texts: Mutex<&'static Texts>,
}

fn menu(app: &AppHandle, waiting: &Waiting, texts: &Texts) -> tauri::Result<Menu<tauri::Wry>> {
    let menu = Menu::new(app)?;
    for (id, (bot, title)) in waiting {
        let who = bot.as_deref().unwrap_or(texts.agent_in_list);
        let label = format!("{who}: {title}");
        menu.append(&MenuItem::with_id(
            app,
            format!("agent:{id}"),
            label,
            true,
            None::<&str>,
        )?)?;
    }
    if !waiting.is_empty() {
        menu.append(&PredefinedMenuItem::separator(app)?)?;
    }
    menu.append(&MenuItem::with_id(
        app,
        "show",
        texts.open,
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        "quit",
        texts.quit,
        true,
        None::<&str>,
    )?)?;
    menu.append(&MenuItem::with_id(
        app,
        "quit_all",
        texts.quit_all,
        true,
        None::<&str>,
    )?)?;
    Ok(menu)
}

fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn quit_all(app: &AppHandle) {
    let daemon = app.state::<Daemon>();
    daemon.quitting.store(true, Ordering::SeqCst);
    if let Err(e) = daemon.client.call("shutdown", serde_json::Value::Null) {
        eprintln!("orpheus: {e:#}");
    }
    app.exit(0);
}

fn build(app: &AppHandle) -> tauri::Result<TrayIcon> {
    TrayIconBuilder::new()
        .icon(Image::from_bytes(REST)?)
        .tooltip("Orpheus")
        .menu(&menu(app, &Waiting::new(), &i18n::EN)?)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "quit" => app.exit(0),
            "quit_all" => quit_all(app),
            "show" => show(app),
            other => {
                if let Some(id) = other.strip_prefix("agent:") {
                    show(app);
                    let _ = app.emit("tray://open", id);
                }
            }
        })
        .build(app)
}

/// Without tray support in the system the app keeps running. The library is
/// loaded at runtime and panics when it is missing.
pub fn create(app: &AppHandle) -> Option<Tray> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(app))) {
        Ok(Ok(icon)) => Some(Tray {
            icon,
            waiting: Mutex::default(),
            texts: Mutex::new(&i18n::EN),
        }),
        Ok(Err(e)) => {
            eprintln!("orpheus: no tray icon: {e}");
            None
        }
        Err(_) => {
            eprintln!("orpheus: no tray icon (library missing)");
            None
        }
    }
}

impl Tray {
    pub fn set_language(&self, app: &AppHandle, language: Language) {
        let texts = i18n::texts(language);
        {
            let mut current = self.texts.lock().unwrap();
            if std::ptr::eq(*current, texts) {
                return;
            }
            *current = texts;
        }
        let waiting = self.waiting.lock().unwrap().clone();
        self.show(app, &waiting);
    }

    pub fn update(&self, app: &AppHandle, event: &HubEvent) {
        let waiting = {
            let mut waiting = self.waiting.lock().unwrap();
            let before = waiting.clone();
            match event {
                HubEvent::Agent { agent } if agent.state == AgentState::NeedsYou => {
                    waiting.insert(agent.id.clone(), (agent.bot.clone(), agent.title.clone()));
                }
                HubEvent::Agent { agent } => {
                    waiting.remove(&agent.id);
                }
                HubEvent::Removed { id } => {
                    waiting.remove(id);
                }
                HubEvent::Message { .. }
                | HubEvent::Settings { .. }
                | HubEvent::Usage { .. }
                | HubEvent::TerminalOpened { .. }
                | HubEvent::TerminalClosed { .. } => {}
            }
            if *waiting == before {
                return;
            }
            waiting.clone()
        };
        self.show(app, &waiting);
    }

    fn show(&self, app: &AppHandle, waiting: &Waiting) {
        let texts = *self.texts.lock().unwrap();
        let count = waiting.len();
        if let Ok(image) = Image::from_bytes(if count > 0 { LIT } else { REST }) {
            let _ = self.icon.set_icon(Some(image));
        }
        let _ = self.icon.set_title((count > 0).then(|| count.to_string()));
        let _ = self.icon.set_tooltip(Some(match count {
            0 => "Orpheus".to_string(),
            n => format!("Orpheus: {} ({n})", texts.your_turn),
        }));
        if let Ok(menu) = menu(app, waiting, texts) {
            let _ = self.icon.set_menu(Some(menu));
        }
    }
}
