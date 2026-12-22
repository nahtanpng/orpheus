//! Shells opened on a project. They are not agents: no card, no hooks, no
//! identity, and they are gone when the daemon stops.

use serde::{Deserialize, Serialize};

use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectTerminal {
    pub id: String,
    pub project: String,
    pub name: String,
}

pub(super) struct OpenTerminal {
    pub info: ProjectTerminal,
    pub pty: Arc<Pty>,
}

/// The shell gets the signal too: it could outlive what runs in it.
fn end(pty: &Pty) {
    pty.hang_up();
    pty.kill();
}

impl Hub {
    pub fn terminals(&self) -> Vec<ProjectTerminal> {
        let open = self.terminals.lock().unwrap();
        open.values().map(|t| t.info.clone()).collect()
    }

    /// Starts a shell at the project's root.
    pub fn open_terminal(self: &Arc<Self>, project: &str) -> Result<ProjectTerminal> {
        // Held until the terminal is in the map and announced, so a shell that
        // exits at once is removed after that.
        let mut open = self.terminals.lock().unwrap();
        anyhow::ensure!(
            !self.closing.load(Ordering::Relaxed),
            "Orpheus is shutting down"
        );
        anyhow::ensure!(
            Path::new(project).is_dir(),
            "the project folder {project} does not exist"
        );
        let name = (1..)
            .map(|n| format!("Terminal {n}"))
            .find(|name| {
                !open
                    .values()
                    .any(|t| t.info.project == project && t.info.name == *name)
            })
            .expect("there is always a free number");
        let info = ProjectTerminal {
            id: uuid::Uuid::new_v4().to_string(),
            project: project.to_string(),
            name,
        };
        let (weak, id) = (Arc::downgrade(self), info.id.clone());
        let pty = Pty::spawn(
            Spawn {
                program: &self.config.programs.shell,
                args: &[],
                cwd: project,
                env: &[],
            },
            || {},
            move |_| {
                if let Some(hub) = weak.upgrade() {
                    hub.forget_terminal(&id);
                }
            },
        )?;
        open.insert(
            info.id.clone(),
            OpenTerminal {
                info: info.clone(),
                pty,
            },
        );
        self.emit(HubEvent::TerminalOpened {
            terminal: info.clone(),
        });
        Ok(info)
    }

    /// Ends the shell and whatever runs in it. One that already ended is fine.
    pub fn close_terminal(&self, id: &str) {
        if let Some(pty) = self.forget_terminal(id) {
            end(&pty);
        }
    }

    fn forget_terminal(&self, id: &str) -> Option<Arc<Pty>> {
        let mut open = self.terminals.lock().unwrap();
        let terminal = open.remove(id)?;
        self.emit(HubEvent::TerminalClosed { id: id.to_string() });
        Some(terminal.pty)
    }

    pub(super) fn terminal_pty(&self, id: &str) -> Option<Arc<Pty>> {
        let open = self.terminals.lock().unwrap();
        open.get(id).map(|t| t.pty.clone())
    }

    pub(super) fn end_terminals(&self) {
        let ptys: Vec<_> = {
            let open = self.terminals.lock().unwrap();
            open.values().map(|t| t.pty.clone()).collect()
        };
        ptys.iter().for_each(|pty| end(pty));
    }
}
