//! Prompts run on a schedule, in the machine's time zone.

use std::str::FromStr;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local, TimeZone};
use croner::Cron;
use serde::{Deserialize, Serialize};

use crate::agent::AgentKind;

/// How late a run still happens, for one missed while the daemon was stopped.
pub const GRACE_MS: u64 = 30 * 60 * 1000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Automation {
    /// Empty on a new one.
    pub id: String,
    pub name: String,
    pub project: String,
    pub prompt: String,
    pub kind: Option<AgentKind>,
    pub bot: Option<String>,
    pub model: Option<String>,
    pub effort: Option<String>,
    /// Token saving mode; the settings decide when absent.
    pub saving: Option<bool>,
    /// `hourly`, `daily HH:MM`, `weekdays HH:MM`, `weekly DAY HH:MM` or `cron <expression>`.
    pub schedule: String,
    /// Run first in the project; when it fails, the run is skipped.
    pub precheck: Option<String>,
    pub worktree: bool,
    pub enabled: bool,
    /// Occurrences count from here: when it was last saved.
    pub since: u64,
    pub last_run_at: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Ran,
    SkippedPrecheck,
    /// The agent of the previous run is still at work.
    SkippedRunning,
    SkippedLimit,
    /// The plan of the agent is almost used up until its next reset.
    SkippedPlan,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Run {
    pub automation: String,
    pub at: u64,
    pub status: RunStatus,
    pub agent: Option<String>,
    pub detail: String,
}

fn cron_of(schedule: &str) -> Result<Cron> {
    let mut words = schedule.split_whitespace();
    let kind = words.next().unwrap_or_default();
    let rest: Vec<&str> = words.collect();
    let at = |time: &str| -> Result<String> {
        let (hour, minute) = time.split_once(':').context("write the time as HH:MM")?;
        let (hour, minute): (u8, u8) = (hour.parse()?, minute.parse()?);
        if hour > 23 || minute > 59 {
            bail!("there is no time {time}");
        }
        Ok(format!("{minute} {hour}"))
    };
    let pattern = match (kind, rest.as_slice()) {
        ("hourly", []) => "0 * * * *".to_string(),
        ("daily", [time]) => format!("{} * * *", at(time)?),
        ("weekdays", [time]) => format!("{} * * 1-5", at(time)?),
        ("weekly", [day, time]) => format!("{} * * {day}", at(time)?),
        ("cron", fields) if fields.len() == 5 => fields.join(" "),
        _ => bail!("the schedule {schedule:?} is not understood"),
    };
    Cron::from_str(&pattern).with_context(|| format!("invalid schedule: {schedule}"))
}

fn next_in<Tz: TimeZone>(schedule: &str, after: DateTime<Tz>) -> Result<DateTime<Tz>> {
    Ok(cron_of(schedule)?.find_next_occurrence(&after, false)?)
}

/// The first occurrence after `after`, in milliseconds.
pub fn next_after(schedule: &str, after: u64) -> Result<u64> {
    let after = Local
        .timestamp_millis_opt(after as i64)
        .single()
        .context("invalid time")?;
    Ok(next_in(schedule, after)?.timestamp_millis() as u64)
}

impl Automation {
    pub fn check(&self) -> Result<()> {
        if self.name.trim().is_empty() {
            bail!("name the automation");
        }
        if self.prompt.trim().is_empty() {
            bail!("write what it has to do");
        }
        if self.kind == Some(AgentKind::Shell) {
            bail!("a terminal can't run a prompt");
        }
        cron_of(&self.schedule).map(|_| ())
    }

    /// Whether an occurrence has come that was neither run nor too old.
    pub fn due(&self, now: u64) -> bool {
        let from = self
            .since
            .max(self.last_run_at.unwrap_or(0))
            .max(now.saturating_sub(GRACE_MS));
        self.enabled && next_after(&self.schedule, from).is_ok_and(|next| next <= now)
    }

    /// `auto/<name>-<date>-<time>`.
    pub fn branch(&self, now: u64) -> String {
        let stamp = Local
            .timestamp_millis_opt(now as i64)
            .single()
            .map(|t| t.format("%Y%m%d-%H%M").to_string())
            .unwrap_or_default();
        format!("auto/{}-{stamp}", crate::worktree::slug(&self.name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn schedules_become_occurrences() {
        // A Friday.
        let from = Utc.with_ymd_and_hms(2026, 12, 11, 10, 30, 0).unwrap();
        let next = |s| next_in(s, from).unwrap().format("%d %H:%M").to_string();
        assert_eq!(next("hourly"), "11 11:00");
        assert_eq!(next("daily 09:05"), "12 09:05");
        assert_eq!(next("weekdays 09:00"), "14 09:00");
        assert_eq!(next("weekly sun 23:00"), "13 23:00");
        assert_eq!(next("cron */15 * * * *"), "11 10:45");
        for bad in [
            "",
            "daily",
            "daily 25:00",
            "weekly 09:00",
            "cron * *",
            "monthly",
        ] {
            assert!(cron_of(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_missed_run_happens_only_while_recent() {
        let hour = 60 * 60 * 1000;
        let now = next_after("hourly", 1_800_000_000_000).unwrap();
        let mut a = Automation {
            schedule: "hourly".into(),
            enabled: true,
            since: now - 3 * hour,
            ..Default::default()
        };
        assert!(a.due(now));
        assert!(a.due(now + GRACE_MS - 1000));
        assert!(!a.due(now + GRACE_MS + 1000));
        a.last_run_at = Some(now);
        assert!(!a.due(now + 1000) && a.due(now + hour));
        // Saving it doesn't run what already passed.
        a.since = now + 1000;
        a.last_run_at = None;
        assert!(!a.due(now + 2000));
        a.enabled = false;
        assert!(!a.due(now + hour));
    }
}
