//! Tokens each agent has used, read from the transcripts.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::prices::{self, Price};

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

/// Reads what the transcript, and those of its subagents, gained since the last time.
pub fn scan(state: &mut Scan, spend: &mut Spend, transcript: &Path) {
    scan_file(state, spend, transcript);
    // Claude files each subagent apart, in a folder named after the session.
    for path in jsonl_files(&transcript.with_extension("").join("subagents"), 2) {
        scan_file(state, spend, &path);
    }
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

fn scan_file(state: &mut Scan, spend: &mut Spend, path: &Path) {
    let Ok(mut file) = File::open(path) else {
        return;
    };
    let progress = state
        .files
        .entry(path.to_string_lossy().into_owned())
        .or_default();
    if file.seek(SeekFrom::Start(progress.offset)).is_err() {
        return;
    }
    let mut reader = BufReader::new(file);
    let mut line = Vec::new();
    loop {
        line.clear();
        let Ok(read) = reader.read_until(b'\n', &mut line) else {
            return;
        };
        // A line still being written is left for the next scan.
        if read == 0 || line.last() != Some(&b'\n') {
            return;
        }
        progress.offset += read as u64;
        let Ok(value) = serde_json::from_slice::<Value>(&line) else {
            continue;
        };
        let found = claude(&value, &mut state.seen).or_else(|| codex(&value, progress));
        let Some((mut model, prompt, tokens)) = found else {
            continue;
        };
        if prices::long_over(&model).is_some_and(|limit| prompt > limit) {
            model.push_str(prices::LONG);
        }
        let hour = value["timestamp"].as_str().and_then(|t| t.get(..13));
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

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
