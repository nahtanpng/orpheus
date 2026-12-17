//! Board, card, diff, usage-limit, and formatting rules (pure Rust, unit-tested).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Datelike, Local, TimeZone, Utc};
use orpheus_core::agent::{Agent, AgentKind, AgentState};
use orpheus_core::hub::HubEvent;
use orpheus_core::spend::{Sum, Tokens};
use orpheus_core::usage::{Usage, Window as LimitWindow};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColumnId {
    Turn,
    Working,
    Done,
    Idle,
}

pub struct ColumnMeta {
    pub id: ColumnId,
    pub title: &'static str,
    pub empty: &'static str,
}

pub const COLUMNS: [ColumnMeta; 4] = [
    ColumnMeta {
        id: ColumnId::Turn,
        title: "Your turn",
        empty: "Nobody is waiting for you.",
    },
    ColumnMeta {
        id: ColumnId::Working,
        title: "Working",
        empty: "No agent running.",
    },
    ColumnMeta {
        id: ColumnId::Done,
        title: "Done",
        empty: "Nothing to review.",
    },
    ColumnMeta {
        id: ColumnId::Idle,
        title: "Idle",
        empty: "Nobody idle.",
    },
];

pub const BEHIND: [ColumnId; 4] = [
    ColumnId::Turn,
    ColumnId::Working,
    ColumnId::Done,
    ColumnId::Idle,
];

pub fn state_name(col: ColumnId) -> &'static str {
    match col {
        ColumnId::Turn => "Your turn",
        ColumnId::Working => "Working",
        ColumnId::Done => "Done",
        ColumnId::Idle => "Idle",
    }
}

pub fn column_of(state: AgentState) -> ColumnId {
    match state {
        AgentState::NeedsYou => ColumnId::Turn,
        AgentState::Starting | AgentState::Working => ColumnId::Working,
        AgentState::Done => ColumnId::Done,
        AgentState::Idle | AgentState::Exited => ColumnId::Idle,
    }
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub fn group_by_column<'a>(agents: &[&'a Agent]) -> HashMap<ColumnId, Vec<&'a Agent>> {
    let mut out: HashMap<ColumnId, Vec<&'a Agent>> = HashMap::new();
    for col in BEHIND {
        out.insert(col, Vec::new());
    }
    for &a in agents {
        out.get_mut(&column_of(a.state)).unwrap().push(a);
    }
    for col in BEHIND {
        let list = out.get_mut(&col).unwrap();
        list.sort_by(|a, b| {
            if col == ColumnId::Turn {
                a.state_since.cmp(&b.state_since)
            } else {
                b.state_since.cmp(&a.state_since)
            }
        });
    }
    out
}

pub fn runners_of<'a>(agents: &[&'a Agent], race: &str) -> Vec<&'a Agent> {
    let mut out: Vec<_> = agents
        .iter()
        .copied()
        .filter(|a| a.race.as_deref() == Some(race))
        .collect();
    out.sort_by(|a, b| {
        a.branch
            .as_deref()
            .unwrap_or("")
            .cmp(b.branch.as_deref().unwrap_or(""))
    });
    out
}

fn root_of<'a>(mut agent: &'a Agent, by_id: &HashMap<&str, &'a Agent>) -> &'a Agent {
    while let Some(parent) = agent.parent.as_deref() {
        let Some(&next) = by_id.get(parent) else {
            break;
        };
        agent = next;
    }
    agent
}

pub fn nested<'a>(agents: &[&'a Agent]) -> Vec<(&'a Agent, usize)> {
    let ids: HashSet<&str> = agents.iter().map(|a| a.id.as_str()).collect();
    fn under<'a>(
        agents: &[&'a Agent],
        ids: &HashSet<&str>,
        parent: Option<&str>,
        depth: usize,
    ) -> Vec<(&'a Agent, usize)> {
        let mut matches: Vec<&'a Agent> = agents
            .iter()
            .copied()
            .filter(|a| {
                let eff = a.parent.as_deref().filter(|p| ids.contains(*p));
                eff == parent
            })
            .collect();
        if depth > 0 {
            matches.sort_by_key(|a| a.created_at);
        }
        let mut out = Vec::new();
        for a in matches {
            out.push((a, depth));
            out.extend(under(agents, ids, Some(a.id.as_str()), depth + 1));
        }
        out
    }
    under(agents, &ids, None, 0)
}

pub fn cards_by_column<'a>(agents: &[&'a Agent]) -> HashMap<ColumnId, Vec<Vec<&'a Agent>>> {
    let by_id: HashMap<&str, &'a Agent> = agents.iter().map(|a| (a.id.as_str(), *a)).collect();
    let mut groups: BTreeMap<String, Vec<&'a Agent>> = BTreeMap::new();
    for &a in agents {
        let key = a
            .race
            .clone()
            .unwrap_or_else(|| root_of(a, &by_id).id.clone());
        groups.entry(key).or_default().push(a);
    }

    let mut out: HashMap<ColumnId, Vec<Vec<&'a Agent>>> = HashMap::new();
    for col in BEHIND {
        out.insert(col, Vec::new());
    }

    for (key, group) in groups {
        let root = by_id.get(key.as_str()).copied();
        let has = |c: ColumnId| group.iter().any(|a| column_of(a.state) == c);
        let column = if let Some(root_agent) = root {
            if has(ColumnId::Turn) {
                ColumnId::Turn
            } else {
                column_of(root_agent.state)
            }
        } else {
            BEHIND.into_iter().find(|c| has(*c)).unwrap_or(ColumnId::Idle)
        };
        let ordered = if let Some(root) = root {
            let mut rest: Vec<&'a Agent> =
                group.into_iter().filter(|a| a.id != root.id).collect();
            rest.sort_by_key(|a| a.created_at);
            let mut v = vec![root];
            v.extend(rest);
            v
        } else {
            runners_of(&group, &key)
        };
        out.get_mut(&column).unwrap().push(ordered);
    }

    for col in BEHIND {
        let since = |group: &[&Agent]| -> u64 {
            let times = group
                .iter()
                .filter(|a| column_of(a.state) == col)
                .map(|a| a.state_since);
            if col == ColumnId::Turn {
                times.min().unwrap_or(0)
            } else {
                times.max().unwrap_or(0)
            }
        };
        out.get_mut(&col).unwrap().sort_by(|a, b| {
            if col == ColumnId::Turn {
                since(a).cmp(&since(b))
            } else {
                since(b).cmp(&since(a))
            }
        });
    }

    out
}

pub fn longest_waiting<'a>(agents: &[&'a Agent]) -> Option<&'a Agent> {
    group_by_column(agents)
        .get(&ColumnId::Turn)
        .and_then(|v| v.first().copied())
}

pub fn sessions_of<'a>(agents: &[&'a Agent], project: &str) -> Vec<&'a Agent> {
    let mut out: Vec<_> = agents
        .iter()
        .copied()
        .filter(|a| a.project == project)
        .collect();
    out.sort_by_key(|a| std::cmp::Reverse(a.created_at));
    out
}

pub fn can_resume(a: &Agent) -> bool {
    a.state == AgentState::Exited && (a.kind == AgentKind::Shell || a.session_id.is_some())
}

pub const KINDS: [(AgentKind, &str); 5] = [
    (AgentKind::Claude, "Claude Code"),
    (AgentKind::Codex, "Codex"),
    (AgentKind::OpenCode, "OpenCode"),
    (AgentKind::Antigravity, "Antigravity CLI"),
    (AgentKind::Shell, "Terminal"),
];

pub fn kind_label(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Claude => "Claude Code",
        AgentKind::Codex => "Codex",
        AgentKind::OpenCode => "OpenCode",
        AgentKind::Antigravity => "Antigravity CLI",
        AgentKind::Shell => "Terminal",
    }
}

pub fn kind_slug(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Claude => "claude",
        AgentKind::Codex => "codex",
        AgentKind::OpenCode => "opencode",
        AgentKind::Antigravity => "antigravity",
        AgentKind::Shell => "shell",
    }
}

pub fn kind_from_slug(slug: &str) -> Option<AgentKind> {
    match slug {
        "claude" => Some(AgentKind::Claude),
        "codex" => Some(AgentKind::Codex),
        "opencode" => Some(AgentKind::OpenCode),
        "antigravity" => Some(AgentKind::Antigravity),
        "shell" => Some(AgentKind::Shell),
        _ => None,
    }
}

pub fn efforts_for_kind(kind: AgentKind) -> &'static [&'static str] {
    match kind {
        AgentKind::Claude => &["low", "medium", "high", "xhigh", "max"],
        AgentKind::Codex => &["low", "medium", "high", "xhigh"],
        AgentKind::OpenCode => &[],
        AgentKind::Antigravity => &["none", "low", "medium", "high", "xhigh", "max"],
        AgentKind::Shell => &[],
    }
}

pub fn search_agents<'a>(agents: &[&'a Agent], query: &str) -> Vec<&'a Agent> {
    let q = query.trim().to_lowercase();
    let mut out: Vec<&'a Agent> = agents
        .iter()
        .copied()
        .filter(|a| {
            let who = a.bot.as_deref().unwrap_or_else(|| kind_slug(a.kind));
            let hay = format!(
                "{} {} {} {}",
                a.title,
                who,
                base_name(&a.project),
                a.branch.as_deref().unwrap_or("")
            )
            .to_lowercase();
            hay.contains(&q)
        })
        .collect();
    out.sort_by_key(|a| if a.state == AgentState::NeedsYou { 0 } else { 1 });
    out
}

pub fn elapsed(since: u64, now: u64) -> String {
    let m = now.saturating_sub(since) / 60_000;
    if m < 1 {
        "now".into()
    } else if m < 60 {
        format!("{m}min")
    } else if m < 1440 {
        format!("{}h", m / 60)
    } else {
        format!("{}d", m / 1440)
    }
}

pub fn money(usd: f64) -> String {
    if usd > 0.0 && usd < 0.01 {
        "<$0.01".into()
    } else {
        format!("${usd:.2}")
    }
}

pub fn estimate(s: &Sum) -> String {
    if !s.unpriced {
        money(s.usd)
    } else if s.usd > 0.0 {
        format!("{} + unpriced", money(s.usd))
    } else {
        "no price".into()
    }
}

pub fn total_tokens(t: &Tokens) -> u64 {
    t.input + t.output + t.cache_read + t.cache_write + t.cache_write_1h
}

pub fn compact_number(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.1}B", n as f64 / 1_000_000_000.0)
            .replace(".0B", "B")
    } else if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
            .replace(".0M", "M")
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
            .replace(".0K", "K")
    } else {
        n.to_string()
    }
}

pub fn breakdown(t: &Tokens) -> String {
    format!(
        "input {} · output {} · cache read {} · cache write {}",
        compact_number(t.input),
        compact_number(t.output),
        compact_number(t.cache_read),
        compact_number(t.cache_write + t.cache_write_1h),
    )
}

pub const NEAR_LIMIT: f64 = 80.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitState {
    Reset,
    Reached,
    Near,
    Ok,
}

pub fn limit_state(w: &LimitWindow, now: u64) -> LimitState {
    if let Some(resets) = w.resets_at
        && resets <= now
    {
        return LimitState::Reset;
    }
    if w.used_percent >= 100.0 {
        LimitState::Reached
    } else if w.used_percent >= NEAR_LIMIT {
        LimitState::Near
    } else {
        LimitState::Ok
    }
}

pub fn provider_label(kind: AgentKind) -> &'static str {
    match kind {
        AgentKind::Claude => "Claude",
        AgentKind::Codex => "Codex",
        AgentKind::OpenCode => "OpenCode",
        AgentKind::Antigravity => "Antigravity",
        AgentKind::Shell => "Terminal",
    }
}

#[derive(Debug, Clone)]
pub struct LimitWarning<'a> {
    pub provider: AgentKind,
    pub window: &'a LimitWindow,
    pub state: LimitState,
}

pub fn limit_warnings<'a>(usage: &'a [Usage], now: u64) -> Vec<LimitWarning<'a>> {
    let mut found = Vec::new();
    for u in usage {
        for w in &u.windows {
            let state = limit_state(w, now);
            if state == LimitState::Near || state == LimitState::Reached {
                found.push(LimitWarning {
                    provider: u.provider,
                    window: w,
                    state,
                });
            }
        }
    }
    found.sort_by(|a, b| {
        if a.state != b.state {
            return if a.state == LimitState::Reached {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            };
        }
        if a.state == LimitState::Reached {
            let ua = a.window.resets_at.unwrap_or(u64::MAX);
            let ub = b.window.resets_at.unwrap_or(u64::MAX);
            ub.cmp(&ua)
        } else {
            b.window
                .used_percent
                .partial_cmp(&a.window.used_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
        }
    });
    found
}

pub fn clock(at_ms: u64, now_ms: u64) -> String {
    let dt = Local
        .timestamp_millis_opt(at_ms as i64)
        .single()
        .unwrap_or_else(Local::now);
    let now_dt = Local
        .timestamp_millis_opt(now_ms as i64)
        .single()
        .unwrap_or_else(Local::now);
    if dt.date_naive() == now_dt.date_naive() {
        dt.format("%H:%M").to_string()
    } else {
        dt.format("%a %H:%M").to_string()
    }
}

pub fn format_timestamp(ms: u64) -> String {
    if ms == 0 {
        return "—".into();
    }
    let Some(dt) = Local.timestamp_millis_opt(ms as i64).single() else {
        return "—".into();
    };
    dt.format("%Y-%m-%d %H:%M").to_string()
}

pub fn limit_note(agent: &Agent, usage: &[Usage], now: u64) -> Option<String> {
    if agent.kind == AgentKind::Shell || agent.state == AgentState::Done {
        return None;
    }
    let windows = usage
        .iter()
        .find(|u| u.provider == agent.kind)
        .map(|u| u.windows.as_slice())
        .unwrap_or(&[]);
    let reached: Vec<_> = windows
        .iter()
        .filter(|w| limit_state(w, now) == LimitState::Reached)
        .collect();
    if reached.is_empty() {
        return None;
    }
    let name = provider_label(agent.kind);
    let at = if reached.iter().all(|w| w.resets_at.is_some()) {
        reached.iter().filter_map(|w| w.resets_at).max()
    } else {
        None
    };
    Some(match at {
        Some(ms) => format!("{name} limit reached · resets {}", clock(ms, now)),
        None => format!("{name} limit reached"),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Period {
    Today,
    Days7,
    Days30,
    All,
}

pub fn period_start(period: Period) -> Option<String> {
    let days_back = match period {
        Period::Today => 0,
        Period::Days7 => 6,
        Period::Days30 => 29,
        Period::All => return None,
    };
    let now = Local::now();
    let midnight_local = Local
        .with_ymd_and_hms(now.year(), now.month(), now.day(), 0, 0, 0)
        .single()?
        - chrono::Duration::days(days_back);
    let utc: DateTime<Utc> = midnight_local.with_timezone(&Utc);
    Some(utc.format("%Y-%m-%dT%H").to_string())
}

pub fn base_name(path: &str) -> &str {
    path.split(['/', '\\'])
        .rfind(|s| !s.is_empty())
        .unwrap_or(path)
}

pub fn slugify(title: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = true;
    for c in title.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
            prev_dash = false;
        } else if !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
        if slug.len() >= 40 {
            break;
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "task".into()
    } else {
        trimmed.into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiffLineKind {
    Add,
    Del,
    Hunk,
    Context,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old: String,
    pub new: String,
    pub text: String,
}

pub fn parse_patch(patch: &str) -> BTreeMap<String, Vec<DiffLine>> {
    let mut files: BTreeMap<String, Vec<DiffLine>> = BTreeMap::new();
    let mut current_file: Option<String> = None;
    let mut lines: Vec<DiffLine> = Vec::new();
    let mut old_no: u64 = 0;
    let mut new_no: u64 = 0;
    let mut in_hunk = false;

    for text in patch.split('\n') {
        if let Some(rest) = text.strip_prefix("diff --git a/")
            && let Some((_, b_part)) = rest.split_once(" b/")
        {
            if let Some(prev) = current_file.take() {
                files.insert(prev, std::mem::take(&mut lines));
            }
            current_file = Some(b_part.to_string());
            in_hunk = false;
            continue;
        }
        if let Some(hunk_rest) = text.strip_prefix("@@ -")
            && let Some((old_part, new_rest)) = hunk_rest.split_once(" +")
        {
            let old_num = old_part
                .split(',')
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(1);
            let new_num = new_rest
                .split([',', ' '])
                .next()
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(1);
            old_no = old_num;
            new_no = new_num;
            in_hunk = true;
            lines.push(DiffLine {
                kind: DiffLineKind::Hunk,
                old: String::new(),
                new: String::new(),
                text: text.to_string(),
            });
            continue;
        }
        if text.starts_with("new file (") {
            new_no = 1;
            in_hunk = true;
            continue;
        }
        if !in_hunk || text.is_empty() {
            continue;
        }
        if text.starts_with('+') {
            lines.push(DiffLine {
                kind: DiffLineKind::Add,
                old: String::new(),
                new: new_no.to_string(),
                text: text.to_string(),
            });
            new_no += 1;
        } else if text.starts_with('-') {
            lines.push(DiffLine {
                kind: DiffLineKind::Del,
                old: old_no.to_string(),
                new: String::new(),
                text: text.to_string(),
            });
            old_no += 1;
        } else if text.starts_with(' ') {
            lines.push(DiffLine {
                kind: DiffLineKind::Context,
                old: old_no.to_string(),
                new: new_no.to_string(),
                text: text.to_string(),
            });
            old_no += 1;
            new_no += 1;
        }
    }
    if let Some(prev) = current_file {
        files.insert(prev, lines);
    }
    files
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffComment {
    pub path: String,
    pub line: u64,
    pub removed: bool,
    pub code: String,
    pub text: String,
}

impl DiffComment {
    pub fn same_line(&self, path: &str, line: u64, removed: bool) -> bool {
        self.path == path && self.line == line && self.removed == removed
    }
}

pub fn format_review(comments: &[DiffComment]) -> String {
    let mut sorted = comments.to_vec();
    sorted.sort_by(|a, b| a.path.cmp(&b.path).then(a.line.cmp(&b.line)));
    let notes: Vec<String> = sorted
        .iter()
        .map(|c| {
            let suffix = if c.removed { " (removed line)" } else { "" };
            format!("{}:{}{suffix}\n> {}\n{}", c.path, c.line, c.code, c.text.trim())
        })
        .collect();
    format!(
        "Review comments on your changes. Please address each one.\n\n{}",
        notes.join("\n\n")
    )
}

pub fn insert_paths(text: &str, at: usize, paths: &[String]) -> String {
    let at = at.min(text.len());
    let is_windows = |p: &str| {
        let b = p.as_bytes();
        (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\'))
            || p.starts_with("\\\\")
    };
    let quoted: Vec<String> = paths
        .iter()
        .map(|p| {
            if p.chars().any(|c| c.is_whitespace() || c == '"' || c == '\'') {
                let mut esc = String::with_capacity(p.len() + 2);
                esc.push('"');
                for c in p.chars() {
                    if c == '"' || (!is_windows(p) && c == '\\') {
                        esc.push('\\');
                    }
                    esc.push(c);
                }
                esc.push('"');
                esc
            } else {
                p.clone()
            }
        })
        .collect();
    let joined = quoted.join(" ");
    let before = &text[..at];
    let after = &text[at..];
    let lead = if !before.is_empty() && !before.ends_with(char::is_whitespace) {
        " "
    } else {
        ""
    };
    let trail = if after.starts_with(char::is_whitespace) {
        ""
    } else {
        " "
    };
    format!("{before}{lead}{joined}{trail}{after}")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    pub every: String,
    pub time: String,
    pub day: String,
    pub cron: String,
}

pub fn parse_schedule(text: &str) -> Schedule {
    let parts: Vec<&str> = text.split_whitespace().collect();
    let every = parts.first().copied().unwrap_or("daily").to_string();
    let mut out = Schedule {
        every: every.clone(),
        time: "09:00".into(),
        day: "mon".into(),
        cron: "0 9 * * *".into(),
    };
    match every.as_str() {
        "daily" | "weekdays" => {
            if let Some(t) = parts.get(1) {
                out.time = (*t).to_string();
            }
        }
        "weekly" => {
            if let Some(d) = parts.get(1) {
                out.day = (*d).to_string();
            }
            if let Some(t) = parts.get(2) {
                out.time = (*t).to_string();
            }
        }
        "cron" if parts.len() > 1 => {
            out.cron = parts[1..].join(" ");
        }
        _ => {}
    }
    out
}

pub fn schedule_text(s: &Schedule) -> String {
    match s.every.as_str() {
        "daily" | "weekdays" => format!("{} {}", s.every, s.time),
        "weekly" => format!("weekly {} {}", s.day, s.time),
        "cron" => format!("cron {}", s.cron.trim()),
        other => other.to_string(),
    }
}

pub fn describe_schedule(text: &str) -> String {
    let s = parse_schedule(text);
    match s.every.as_str() {
        "hourly" => "every hour".into(),
        "daily" => format!("every day at {}", s.time),
        "weekdays" => format!("weekdays at {}", s.time),
        "weekly" => format!("every {} at {}", s.day, s.time),
        _ => format!("cron {}", s.cron),
    }
}

pub fn reduce_event(
    agents: &mut HashMap<String, Agent>,
    messages: &mut Vec<orpheus_core::messages::Message>,
    usage: &mut Vec<Usage>,
    event: HubEvent,
) {
    match event {
        HubEvent::Agent { agent } => {
            agents.insert(agent.id.clone(), *agent);
        }
        HubEvent::Removed { id } => {
            agents.remove(&id);
        }
        HubEvent::Settings { .. } => {}
        HubEvent::Usage { usage: next } => {
            *usage = next;
        }
        HubEvent::Message { message } => {
            if !messages.iter().any(|m| m.id == message.id) {
                messages.push(*message);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_patch_and_formats_review() {
        let patch = "\
diff --git a/src/lib.rs b/src/lib.rs
@@ -10,2 +10,3 @@ fn demo() {
 context
-old line
+new line
+extra line
";
        let files = parse_patch(patch);
        let lines = files.get("src/lib.rs").unwrap();
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0].kind, DiffLineKind::Hunk);
        assert_eq!(lines[2].kind, DiffLineKind::Del);
        assert_eq!(lines[2].old, "11");
        assert_eq!(lines[3].kind, DiffLineKind::Add);
        assert_eq!(lines[3].new, "11");

        let review = format_review(&[DiffComment {
            path: "src/lib.rs".into(),
            line: 11,
            removed: false,
            code: "+new line".into(),
            text: "Rename this".into(),
        }]);
        assert!(review.contains("src/lib.rs:11"));
        assert!(review.contains("> +new line"));
        assert!(review.contains("Rename this"));
    }

    #[test]
    fn inserts_paths_with_spaces_quoted() {
        let out = insert_paths("Look at", 7, &["/tmp/my file.png".into()]);
        assert_eq!(out, "Look at \"/tmp/my file.png\" ");
    }

    #[test]
    fn schedule_roundtrip() {
        let s = parse_schedule("weekly mon 09:30");
        assert_eq!(schedule_text(&s), "weekly mon 09:30");
        assert_eq!(describe_schedule("weekly mon 09:30"), "every mon at 09:30");
    }
}
