//! SQLite persistence.

use std::path::Path;

use anyhow::Result;
use rusqlite::{Connection, OptionalExtension, params};

use crate::agent::Agent;
use crate::automations::{Automation, Run};
use crate::messages::Message;
use crate::project_config::Commands;
use crate::spend::Scan;

pub struct Store {
    db: Connection,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS scans (agent TEXT PRIMARY KEY, data TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS trusted_commands (project TEXT PRIMARY KEY, commands TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS automations (id TEXT PRIMARY KEY, data TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS automation_runs (id INTEGER PRIMARY KEY AUTOINCREMENT, automation TEXT NOT NULL, data TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS projects (path TEXT PRIMARY KEY, added_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS agents (id TEXT PRIMARY KEY, data TEXT NOT NULL, archived INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    thread TEXT NOT NULL,
    from_agent TEXT NOT NULL,
    from_name TEXT NOT NULL,
    to_agent TEXT NOT NULL,
    to_name TEXT NOT NULL,
    kind TEXT NOT NULL,
    subject TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
";

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(SCHEMA)?;
        Ok(Store { db })
    }

    pub fn add_project(&self, path: &str) -> Result<()> {
        self.db.execute(
            "INSERT OR IGNORE INTO projects (path, added_at) VALUES (?1, ?2)",
            params![path, crate::now_ms() as i64],
        )?;
        Ok(())
    }

    /// Takes a project off the list. Its tasks and its folder are left alone.
    pub fn remove_project(&self, path: &str) -> Result<()> {
        self.db
            .execute("DELETE FROM projects WHERE path = ?1", [path])?;
        Ok(())
    }

    pub fn projects(&self) -> Result<Vec<String>> {
        let mut q = self
            .db
            .prepare("SELECT path FROM projects ORDER BY added_at")?;
        let rows = q.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// The commands of a project the user approved.
    pub fn trusted_commands(&self, project: &str) -> Result<Commands> {
        let row: Option<String> = self
            .db
            .query_row(
                "SELECT commands FROM trusted_commands WHERE project = ?1",
                [project],
                |r| r.get(0),
            )
            .optional()?;
        Ok(match row {
            Some(json) => serde_json::from_str(&json)?,
            None => Commands::default(),
        })
    }

    pub fn trust_commands(&self, project: &str, commands: &Commands) -> Result<()> {
        self.db.execute(
            "INSERT INTO trusted_commands (project, commands) VALUES (?1, ?2)
             ON CONFLICT(project) DO UPDATE SET commands = excluded.commands",
            params![project, serde_json::to_string(commands)?],
        )?;
        Ok(())
    }

    pub fn automations(&self) -> Result<Vec<Automation>> {
        let mut q = self
            .db
            .prepare("SELECT data FROM automations ORDER BY rowid")?;
        let rows = q.query_map([], |r| r.get::<_, String>(0))?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    pub fn save_automation(&self, automation: &Automation) -> Result<()> {
        self.db.execute(
            "INSERT INTO automations (id, data) VALUES (?1, ?2)
             ON CONFLICT(id) DO UPDATE SET data = excluded.data",
            params![automation.id, serde_json::to_string(automation)?],
        )?;
        Ok(())
    }

    pub fn delete_automation(&self, id: &str) -> Result<()> {
        self.db
            .execute("DELETE FROM automations WHERE id = ?1", [id])?;
        self.db
            .execute("DELETE FROM automation_runs WHERE automation = ?1", [id])?;
        Ok(())
    }

    pub fn add_run(&self, run: &Run) -> Result<()> {
        self.db.execute(
            "INSERT INTO automation_runs (automation, data) VALUES (?1, ?2)",
            params![run.automation, serde_json::to_string(run)?],
        )?;
        Ok(())
    }

    /// The latest runs of an automation, the newest first.
    pub fn runs(&self, automation: &str, limit: u32) -> Result<Vec<Run>> {
        let mut q = self.db.prepare(
            "SELECT data FROM automation_runs WHERE automation = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = q.query_map(params![automation, limit], |r| r.get::<_, String>(0))?;
        rows.map(|row| Ok(serde_json::from_str(&row?)?)).collect()
    }

    pub fn save_agent(&self, agent: &Agent) -> Result<()> {
        self.db.execute(
            "INSERT INTO agents (id, data) VALUES (?1, ?2)
             ON CONFLICT(id) DO UPDATE SET data = excluded.data",
            params![agent.id, serde_json::to_string(agent)?],
        )?;
        Ok(())
    }

    pub fn archive_agent(&self, id: &str) -> Result<()> {
        self.db
            .execute("UPDATE agents SET archived = 1 WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn unarchive_agent(&self, id: &str) -> Result<Agent> {
        self.db
            .execute("UPDATE agents SET archived = 0 WHERE id = ?1", [id])?;
        let data: String =
            self.db
                .query_row("SELECT data FROM agents WHERE id = ?1", [id], |r| r.get(0))?;
        Ok(serde_json::from_str(&data)?)
    }

    pub fn agents(&self) -> Result<Vec<Agent>> {
        self.agents_where(false)
    }

    pub fn archived_agents(&self) -> Result<Vec<Agent>> {
        self.agents_where(true)
    }

    fn agents_where(&self, archived: bool) -> Result<Vec<Agent>> {
        let mut q = self
            .db
            .prepare("SELECT data FROM agents WHERE archived = ?1")?;
        let rows = q.query_map([archived], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_str(&row?)?);
        }
        Ok(out)
    }

    /// Where the reading of the agent's transcripts stopped.
    pub fn scan(&self, agent: &str) -> Result<Scan> {
        let data: Option<String> = self
            .db
            .query_row("SELECT data FROM scans WHERE agent = ?1", [agent], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(match data {
            Some(data) => serde_json::from_str(&data)?,
            None => Scan::default(),
        })
    }

    pub fn save_scan(&self, agent: &str, scan: &Scan) -> Result<()> {
        self.db.execute(
            "INSERT INTO scans (agent, data) VALUES (?1, ?2)
             ON CONFLICT(agent) DO UPDATE SET data = excluded.data",
            params![agent, serde_json::to_string(scan)?],
        )?;
        Ok(())
    }

    pub fn add_message(&self, m: &Message) -> Result<i64> {
        self.db.execute(
            "INSERT INTO messages (thread, from_agent, from_name, to_agent, to_name, kind, subject, body, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                m.thread, m.from_agent, m.from_name, m.to_agent, m.to_name, m.kind.as_str(),
                m.subject, m.body, m.created_at as i64
            ],
        )?;
        Ok(self.db.last_insert_rowid())
    }

    pub fn messages(&self) -> Result<Vec<Message>> {
        let mut q = self.db.prepare(
            "SELECT id, thread, from_agent, from_name, to_agent, to_name, kind, subject, body, created_at
             FROM messages ORDER BY id",
        )?;
        let rows = q.query_map([], |r| {
            Ok(Message {
                id: r.get(0)?,
                thread: r.get(1)?,
                from_agent: r.get(2)?,
                from_name: r.get(3)?,
                to_agent: r.get(4)?,
                to_name: r.get(5)?,
                kind: r.get::<_, String>(6)?.parse().unwrap_or_default(),
                subject: r.get(7)?,
                body: r.get(8)?,
                created_at: r.get::<_, i64>(9)? as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
}
