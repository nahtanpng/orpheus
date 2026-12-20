//! Tokens each agent has used, read from the transcripts.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::prices::{self, Price};
use crate::usage::{self, Usage};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tokens {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub cache_write_1h: u64,
}

impl Tokens {
    pub fn add(&mut self, other: &Tokens) {
        self.input += other.input;
        self.output += other.output;
        self.cache_read += other.cache_read;
        self.cache_write += other.cache_write;
        self.cache_write_1h += other.cache_write_1h;
    }
}

/// Tokens by UTC hour (`2026-12-14T10`) and model, so any period can be summed.
pub type Spend = BTreeMap<String, BTreeMap<String, Tokens>>;

/// Where the last scan stopped. Kept apart from the agent: it can grow large.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Scan {
    files: BTreeMap<String, Progress>,
    /// Answers already counted: a resumed conversation can repeat them.
    seen: HashSet<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Progress {
    offset: u64,
    /// Codex only: the model of the turn and the running totals.
    model: Option<String>,
    total: Option<[u64; 3]>,
}

/// Tokens of a period, priced.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Sum {
    pub tokens: Tokens,
    pub usd: f64,
    /// Some model has no known price, so `usd` leaves it out.
    pub unpriced: bool,
}

impl Sum {
    pub fn add(&mut self, other: &Sum) {
        self.tokens.add(&other.tokens);
        self.usd += other.usd;
        self.unpriced |= other.unpriced;
    }

    pub fn is_empty(&self) -> bool {
        self.tokens == Tokens::default()
    }
}

/// Adds up the hours from `since` on.
pub fn sum(spend: &Spend, since: Option<&str>, user: &BTreeMap<String, Price>) -> Sum {
    let mut sum = Sum::default();
    for (_, models) in spend
        .iter()
        .filter(|(hour, _)| since.is_none_or(|s| hour.as_str() >= s))
    {
        for (model, tokens) in models {
            sum.tokens.add(tokens);
            match prices::find(user, model) {
                Some(price) => sum.usd += prices::cost(price, tokens),
                None => sum.unpriced = true,
            }
        }
    }
    sum
}

/// The same hours, added up by UTC day (`2026-12-14`). The first day of a period
/// that starts in the middle of a UTC day only has the part after `since`.
pub fn sum_by_day(
    spend: &Spend,
    since: Option<&str>,
    user: &BTreeMap<String, Price>,
) -> BTreeMap<String, Sum> {
    let mut days = BTreeMap::<String, Sum>::new();
    for (hour, models) in spend
        .iter()
        .filter(|(hour, _)| since.is_none_or(|s| hour.as_str() >= s))
    {
        // An hour without a time stamp has no day to be drawn on.
        let Some(day) = hour.get(..10) else { continue };
        let one: Spend = BTreeMap::from([(hour.clone(), models.clone())]);
        days.entry(day.to_string())
            .or_default()
            .add(&sum(&one, None, user));
    }
    days
}

/// Reads what the transcript, and those of its subagents, gained since the last
/// time. Returns the plan limits a Codex transcript reported last in that part.
pub fn scan(state: &mut Scan, spend: &mut Spend, transcript: &Path) -> Option<Usage> {
    let limits = scan_file(state, spend, transcript);
    // Claude files each subagent apart, in a folder named after the session.
    for path in jsonl_files(&transcript.with_extension("").join("subagents"), 2) {
        scan_file(state, spend, &path);
    }
    limits
}

fn jsonl_files(dir: &Path, depth: u8) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .flat_map(|e| {
            let path = e.path();
            if path.is_dir() && depth > 1 {
                jsonl_files(&path, depth - 1)
            } else if path.extension().is_some_and(|e| e == "jsonl") {
                vec![path]
            } else {
                Vec::new()
            }
        })
        .collect()
}

fn scan_file(state: &mut Scan, spend: &mut Spend, path: &Path) -> Option<Usage> {
    let mut file = File::open(path).ok()?;
    let progress = state
        .files
        .entry(path.to_string_lossy().into_owned())
        .or_default();
    if file.seek(SeekFrom::Start(progress.offset)).is_err() {
        return None;
    }
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    let mut limits = None;
    loop {
        line.clear();
        let Ok(read) = reader.read_until(b'\n', &mut line) else {
            return limits;
        };
        // A line still being written is left for the next scan.
        if read == 0 || line.last() != Some(&b'\n') {
            return limits;
        }
        progress.offset += read as u64;
        let Ok(value) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        limits = usage::codex(&value).or(limits);
        let found = claude(&value, &mut state.seen)
            .or_else(|| codex(&value, progress))
            .or_else(|| antigravity(&value));
        let Some((mut model, prompt, tokens)) = found else {
            continue;
        };
        if prices::long_over(&model).is_some_and(|limit| prompt > limit) {
            model.push_str(prices::LONG);
        }
        let hour = value["timestamp"]
            .as_str()
            .or_else(|| value["created_at"].as_str())
            .and_then(|t| t.get(..13));
        spend
            .entry(hour.unwrap_or_default().to_string())
            .or_default()
            .entry(model)
            .or_default()
            .add(&tokens);
    }
}

/// Model, prompt size and tokens of one answer.
type Found = (String, u64, Tokens);

fn claude(line: &Value, seen: &mut HashSet<String>) -> Option<Found> {
    if line["type"] != "assistant" {
        return None;
    }
    let message = &line["message"];
    let usage = &message["usage"];
    let count = |v: &Value| v.as_u64().unwrap_or(0);
    let written = count(&usage["cache_creation_input_tokens"]);
    let hour_long = count(&usage["cache_creation"]["ephemeral_1h_input_tokens"]).min(written);
    let tokens = Tokens {
        input: count(&usage["input_tokens"]),
        output: count(&usage["output_tokens"]),
        cache_read: count(&usage["cache_read_input_tokens"]),
        cache_write: written - hour_long,
        cache_write_1h: hour_long,
    };
    // Messages written by Claude Code itself report no tokens.
    if tokens == Tokens::default() {
        return None;
    }
    // Each block of an answer is a line of its own, with the same usage.
    if let Some(id) = message["id"].as_str()
        && !seen.insert(id.to_string())
    {
        return None;
    }
    let model = message["model"].as_str().unwrap_or("unknown").to_string();
    let prompt = tokens.input + tokens.cache_read + written;
    Some((model, prompt, tokens))
}

fn codex(line: &Value, progress: &mut Progress) -> Option<Found> {
    let payload = &line["payload"];
    if line["type"] == "turn_context" {
        progress.model = payload["model"].as_str().map(String::from);
    }
    if payload["type"] != "token_count" {
        return None;
    }
    let count = |v: &Value| v.as_u64().unwrap_or(0);
    let total = &payload["info"]["total_token_usage"];
    let now = [
        count(&total["input_tokens"]),
        count(&total["cached_input_tokens"]),
        count(&total["output_tokens"]),
    ];
    // The running totals are compared, as the same event can be written twice.
    let before = progress.total.replace(now).unwrap_or_default();
    let before = if now[0] < before[0] { [0; 3] } else { before };
    let [input, cached, output] = [0, 1, 2].map(|i| now[i].saturating_sub(before[i]));
    let tokens = Tokens {
        // Codex's input already includes what came from the cache.
        input: input.saturating_sub(cached),
        output,
        cache_read: cached,
        ..Tokens::default()
    };
    if tokens == Tokens::default() {
        return None;
    }
    let model = progress.model.clone().unwrap_or_else(|| "unknown".into());
    let prompt = count(&payload["info"]["last_token_usage"]["input_tokens"]);
    Some((model, prompt, tokens))
}

fn antigravity(line: &Value) -> Option<Found> {
    if line["type"] != "PLANNER_RESPONSE" {
        return None;
    }
    let count = |key: &str| line[key].as_u64().unwrap_or(0);
    let input = count("input_tokens");
    let output = count("output_tokens");
    let cache_read = count("cache_read_tokens");
    let tokens = Tokens {
        input,
        output,
        cache_read,
        ..Tokens::default()
    };
    if tokens == Tokens::default() {
        return None;
    }
    let model = line["model"].as_str().unwrap_or("unknown").to_string();
    Some((model, input + cache_read, tokens))
}

/// Reads an OpenCode session's assistant tokens from its local database.
pub fn opencode_spend(session: &str) -> Spend {
    let mut out = Spend::new();
    let path = std::env::var_os("OPENCODE_DB")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    crate::platform::home_dir()
                        .unwrap_or_default()
                        .join(".local/share")
                })
                .join("opencode/opencode.db")
        });
    let Ok(conn) = rusqlite::Connection::open_with_flags(
        &path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    ) else {
        return out;
    };
    let _ = conn.busy_timeout(std::time::Duration::from_millis(500));
    let Ok(mut stmt) = conn
        .prepare("SELECT data FROM session_message WHERE session_id = ?1 AND type = 'assistant'")
    else {
        return out;
    };
    let Ok(rows) = stmt.query_map([session], |row| row.get::<_, String>(0)) else {
        return out;
    };
    for data in rows.flatten() {
        let Ok(v) = serde_json::from_str::<Value>(&data) else {
            continue;
        };
        let count = |key: &str| v["tokens"][key].as_u64().unwrap_or(0);
        let tokens = Tokens {
            input: count("input"),
            output: count("output") + count("reasoning"),
            cache_read: v["tokens"]["cache"]["read"].as_u64().unwrap_or(0),
            cache_write: v["tokens"]["cache"]["write"].as_u64().unwrap_or(0),
            ..Tokens::default()
        };
        if tokens == Tokens::default() {
            continue;
        }
        let model = v["model"]["id"].as_str().unwrap_or("unknown").to_string();
        let created = v["time"]["created"].as_i64().unwrap_or(0);
        let hour = chrono::DateTime::<chrono::Utc>::from_timestamp_millis(created)
            .map(|t| t.format("%Y-%m-%dT%H").to_string())
            .unwrap_or_default();
        out.entry(hour)
            .or_default()
            .entry(model)
            .or_default()
            .add(&tokens);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    #[test]
    fn hours_are_added_up_by_utc_day_from_the_start_of_the_period() {
        let tokens = |input| Tokens {
            input,
            ..Tokens::default()
        };
        let mut spend = Spend::new();
        for (hour, input) in [
            ("2026-12-14T23", 100),
            ("2026-12-15T00", 200),
            ("2026-12-15T09", 300),
        ] {
            spend.insert(
                hour.into(),
                BTreeMap::from([("some-model".into(), tokens(input))]),
            );
        }
        let user = BTreeMap::new();
        let days = sum_by_day(&spend, None, &user);
        assert_eq!(days["2026-12-14"].tokens.input, 100);
        assert_eq!(days["2026-12-15"].tokens.input, 500);
        // A period that starts at 09:00 only has the part after it on the first day.
        let later = sum_by_day(&spend, Some("2026-12-15T09"), &user);
        assert_eq!(later.len(), 1);
        assert_eq!(later["2026-12-15"].tokens.input, 300);
    }

    fn answer(id: &str, model: &str, input: u64) -> String {
        let line = json!({"type": "assistant", "timestamp": "2026-12-14T10:11:12Z", "message": {
            "id": id, "model": model, "usage": {
                "input_tokens": input, "output_tokens": 2, "cache_read_input_tokens": 3,
                "cache_creation_input_tokens": 10,
                "cache_creation": {"ephemeral_1h_input_tokens": 4}}}});
        format!("{line}\n")
    }

    fn append(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut file = File::options()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        file.write_all(text.as_bytes()).unwrap();
    }

    #[test]
    fn counts_each_claude_answer_once_across_scans_and_files() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("s.jsonl");
        let (mut state, mut spend) = (Scan::default(), Spend::new());

        let one = answer("m1", "claude-opus-5-5", 100);
        let two = answer("m2", "claude-haiku-5-5", 200_000);
        append(&main, &one);
        append(&main, &one);
        append(&main, &two[..20]);
        scan(&mut state, &mut spend, &main);
        append(&main, &two[20..]);
        append(
            &dir.path().join("s/subagents/agent-a.jsonl"),
            &answer("m3", "claude-opus-5-5", 5),
        );
        scan(&mut state, &mut spend, &main);
        // A resumed conversation copies earlier answers into a new file.
        let resumed = dir.path().join("t.jsonl");
        append(&resumed, &one);
        scan(&mut state, &mut spend, &resumed);

        let hour = &spend["2026-12-14T10"];
        let opus = hour["claude-opus-5-5"];
        assert_eq!((opus.input, opus.output, opus.cache_read), (105, 4, 6));
        assert_eq!((opus.cache_write, opus.cache_write_1h), (12, 8));
        assert_eq!(hour["claude-haiku-5-5+long"].input, 200_000);
    }

    #[test]
    fn counts_codex_by_the_running_totals() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("r.jsonl");
        let count = |input: u64, cached: u64| {
            let line = json!({"type": "event_msg", "timestamp": "2026-12-14T11:00:00Z",
                "payload": {"type": "token_count", "info": {
                    "total_token_usage": {"input_tokens": input, "cached_input_tokens": cached, "output_tokens": 1},
                    "last_token_usage": {"input_tokens": 1}}}});
            format!("{line}\n")
        };
        append(
            &path,
            "{\"type\":\"turn_context\",\"payload\":{\"model\":\"gpt-x\"}}\n",
        );
        append(&path, &count(100, 40));
        append(&path, &count(100, 40));
        let (mut state, mut spend) = (Scan::default(), Spend::new());
        scan(&mut state, &mut spend, &path);
        append(&path, &count(150, 60));
        scan(&mut state, &mut spend, &path);

        let t = spend["2026-12-14T11"]["gpt-x"];
        assert_eq!((t.input, t.cache_read, t.output), (90, 60, 1));
    }

    #[test]
    fn brings_the_codex_limits_along() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("r.jsonl");
        let count = |used: u64| {
            let line = json!({"type": "event_msg", "timestamp": "2026-12-14T11:00:00Z",
                "payload": {"type": "token_count", "info": null,
                    "rate_limits": {"primary": {"used_percent": used, "window_minutes": 300}}}});
            format!("{line}\n")
        };
        append(&path, &count(10));
        append(&path, &count(30));
        let (mut state, mut spend) = (Scan::default(), Spend::new());
        let limits = scan(&mut state, &mut spend, &path).unwrap();
        assert_eq!(limits.windows[0].used_percent, 30.0);
        assert!(spend.is_empty());
        assert!(scan(&mut state, &mut spend, &path).is_none());
    }

    #[test]
    fn sums_a_period_and_flags_unknown_prices() {
        let tokens = Tokens {
            input: 1_000_000,
            ..Tokens::default()
        };
        let hour = |model: &str| BTreeMap::from([(model.to_string(), tokens)]);
        let spend = Spend::from([
            ("2026-12-13T23".into(), hour("claude-opus-5-5")),
            ("2026-12-14T00".into(), hour("mystery")),
        ]);
        let none = BTreeMap::new();
        let all = sum(&spend, None, &none);
        assert_eq!(
            (all.usd, all.unpriced, all.tokens.input),
            (4.0, true, 2_000_000)
        );
        assert_eq!(sum(&spend, Some("2026-12-14T00"), &none).usd, 0.0);
    }
}

#[cfg(test)]
mod antigravity_tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn counts_antigravity_planner_tokens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("transcript.jsonl");
        let mut file = std::fs::File::create(&path).unwrap();
        writeln!(
            file,
            "{}",
            serde_json::json!({
                "type": "PLANNER_RESPONSE", "model": "gemini-4-hydrogen-high",
                "created_at": "2026-12-13T12:22:28Z", "step_index": 1,
                "input_tokens": 1000, "cache_read_tokens": 500, "output_tokens": 120
            })
        )
        .unwrap();
        let (mut state, mut spend) = (Scan::default(), Spend::new());
        assert!(scan(&mut state, &mut spend, &path).is_none());
        let tokens = spend["2026-12-13T12"]["gemini-4-hydrogen-high"];
        assert_eq!(tokens.input, 1000);
        assert_eq!(tokens.cache_read, 500);
        assert_eq!(tokens.output, 120);
    }
}
