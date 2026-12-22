//! The models each installed agent CLI offers. Listing them costs no tokens:
//! Claude Code answers a `list_models` control request without an API turn, and
//! Codex prints its catalog with `codex debug models`.

use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agent::AgentKind;
use crate::launch::Programs;

const LIMIT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Model {
    /// What is passed to `--model`.
    pub value: String,
    pub name: String,
    pub hint: String,
    /// Effort levels the model accepts: `None` when the CLI doesn't say,
    /// empty when the model takes none.
    pub efforts: Option<Vec<String>>,
    /// Older models and pinned versions, listed apart.
    pub folded: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Cli,
    /// The CLI could not say, so these are the names known to work.
    BuiltIn,
    /// The CLI is not installed.
    Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    pub models: Vec<Model>,
    /// Effort levels of the CLI's own default model, when it says.
    pub default_efforts: Vec<String>,
    pub source: Source,
    pub problem: Option<String>,
}

pub fn list(kind: AgentKind, programs: &Programs, dir: &Path) -> Catalog {
    let (program, name, listed) = match kind {
        AgentKind::Claude => (&programs.claude, "Claude Code", claude(programs, dir)),
        AgentKind::Codex => (&programs.codex, "Codex", codex(programs, dir)),
        AgentKind::OpenCode => (&programs.opencode, "OpenCode", opencode(programs, dir)),
        AgentKind::Antigravity => (
            &programs.antigravity,
            "Antigravity CLI",
            antigravity(programs, dir),
        ),
        AgentKind::Shell => return catalog(Vec::new(), Vec::new(), Source::Cli),
    };
    listed.unwrap_or_else(|e| {
        let missing = e
            .downcast_ref::<std::io::Error>()
            .is_some_and(|e| e.kind() == ErrorKind::NotFound);
        if missing {
            return Catalog {
                problem: Some(format!("{program} was not found on PATH.")),
                ..catalog(Vec::new(), Vec::new(), Source::Missing)
            };
        }
        eprintln!("orpheus: listing the models of {name}: {e:#}");
        Catalog {
            problem: Some(format!("Could not ask {name}. Showing the built-in list.")),
            ..built_in(kind)
        }
    })
}

fn catalog(models: Vec<Model>, default_efforts: Vec<String>, source: Source) -> Catalog {
    Catalog {
        models,
        default_efforts,
        source,
        problem: None,
    }
}

fn built_in(kind: AgentKind) -> Catalog {
    let names: &[(&str, &str)] = match kind {
        AgentKind::Claude => &[
            ("fable", "Fable"),
            ("opus", "Opus"),
            ("sonnet", "Sonnet"),
            ("haiku", "Haiku"),
        ],
        AgentKind::Codex => &[
            ("gpt-6.2-sol", "GPT-6.2-Sol"),
            ("gpt-6.2-astra", "GPT-6.2-Astra"),
            ("gpt-6.1-terra", "GPT-6.1 Terra"),
            ("gpt-6-luna", "GPT-6-Luna"),
        ],
        AgentKind::OpenCode => &[
            ("opencode/big-pickle", "OpenCode Big Pickle"),
            (
                "anthropic/claude-sonnet-4-5",
                "Claude Sonnet 4.5 (OpenCode)",
            ),
            ("openai/gpt-5", "GPT-5 (OpenCode)"),
        ],
        AgentKind::Antigravity => &[
            ("gemini-4-hydrogen-high", "Gemini 4 Hydrogen (High)"),
            ("gemini-4-hydrogen-medium", "Gemini 4 Hydrogen (Medium)"),
            ("gemini-4-hydrogen-low", "Gemini 4 Hydrogen (Low)"),
        ],
        AgentKind::Shell => &[],
    };
    let models = names
        .iter()
        .map(|&(value, name)| Model {
            value: value.into(),
            name: name.into(),
            hint: value.into(),
            ..Model::default()
        })
        .collect();
    catalog(models, Vec::new(), Source::BuiltIn)
}

fn claude(programs: &Programs, dir: &Path) -> Result<Catalog> {
    let request = concat!(
        r#"{"type":"control_request","request_id":"models","request":{"subtype":"list_models"}}"#,
        "\n"
    );
    // No user message is sent, so there is no API turn. Hooks and MCP servers
    // have no business running for a list.
    let out = capture(
        &programs.claude,
        &[
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--no-session-persistence",
            "--strict-mcp-config",
            "--settings",
            r#"{"disableAllHooks":true}"#,
        ],
        request,
        dir,
        LIMIT,
    )?;
    parse_claude(&out)
}

fn codex(programs: &Programs, dir: &Path) -> Result<Catalog> {
    parse_codex(&capture(
        &programs.codex,
        &["debug", "models"],
        "",
        dir,
        LIMIT,
    )?)
}

fn opencode(programs: &Programs, dir: &Path) -> Result<Catalog> {
    parse_opencode(&capture(&programs.opencode, &["models"], "", dir, LIMIT)?)
}

const ANTIGRAVITY_EFFORTS: [&str; 6] = ["none", "low", "medium", "high", "xhigh", "max"];

fn antigravity(programs: &Programs, dir: &Path) -> Result<Catalog> {
    parse_antigravity(&capture(
        &programs.antigravity,
        &["models"],
        "",
        dir,
        LIMIT,
    )?)
}

fn parse_opencode(out: &str) -> Result<Catalog> {
    let models: Vec<Model> = out
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.contains(' '))
        .map(|line| Model {
            value: line.to_string(),
            name: line.rsplit('/').next().unwrap_or(line).to_string(),
            hint: line.split('/').next().unwrap_or("").to_string(),
            efforts: None,
            folded: false,
        })
        .collect();
    if models.is_empty() {
        bail!("OpenCode listed no models");
    }
    Ok(catalog(models, Vec::new(), Source::Cli))
}

fn parse_antigravity(out: &str) -> Result<Catalog> {
    let models: Vec<Model> = out
        .lines()
        .filter_map(|line| {
            let (value, name) = line.split_once('\t')?;
            let value = value.trim();
            (!value.is_empty()).then(|| Model {
                value: value.to_string(),
                name: name.trim().to_string(),
                hint: "Antigravity CLI".into(),
                efforts: Some(
                    ANTIGRAVITY_EFFORTS
                        .iter()
                        .map(|e| (*e).to_string())
                        .collect(),
                ),
                folded: false,
            })
        })
        .collect();
    if models.is_empty() {
        bail!("Antigravity listed no models");
    }
    Ok(catalog(
        models,
        ANTIGRAVITY_EFFORTS
            .iter()
            .map(|e| (*e).to_string())
            .collect(),
        Source::Cli,
    ))
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// Reads the answer to `list_models` among the lines of a stream-json output.
fn parse_claude(out: &str) -> Result<Catalog> {
    let response = out
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .find(|v| v["type"] == "control_response" && v["response"]["request_id"] == "models")
        .context("no answer to list_models")?;
    let listed = response["response"]["response"]["models"]
        .as_array()
        .context("list_models answered without models")?;

    // A CLI that says which models take an effort also means it when it doesn't.
    let knows_effort = listed.iter().any(|m| m["supportsEffort"] == true);
    let efforts = |m: &Value| -> Option<Vec<String>> {
        match m["supportedEffortLevels"].as_array() {
            Some(levels) => Some(
                levels
                    .iter()
                    .filter_map(|e| e.as_str())
                    .map(String::from)
                    .collect(),
            ),
            None => knows_effort.then(Vec::new),
        }
    };
    let mut models = Vec::new();
    let mut older: Vec<Model> = Vec::new();
    let mut pinned: Vec<Model> = Vec::new();
    let mut default_efforts = Vec::new();
    for m in listed {
        let value = text(&m["value"]);
        // Orpheus has its own Default entry: no `--model` at all.
        if value == "default" {
            default_efforts = efforts(m).unwrap_or_default();
            continue;
        }
        if value.is_empty() {
            continue;
        }
        let name = text(&m["displayName"]);
        let resolved = text(&m["resolvedModel"]);
        // A full id stands for one version; an alias follows the newest one.
        let version = value.starts_with("claude-") && !value.contains('[');
        let plain = value.split('[').next().unwrap_or_default();
        if resolved.starts_with("claude-") && resolved != plain && value != "opusplan" {
            let named = name.chars().any(|c| c.is_ascii_digit());
            pinned.push(Model {
                name: if named {
                    name.clone()
                } else {
                    resolved.clone()
                },
                hint: resolved.clone(),
                value: resolved,
                efforts: efforts(m),
                folded: true,
            });
        }
        let model = Model {
            name,
            hint: value.clone(),
            efforts: efforts(m),
            folded: version,
            value,
        };
        if version {
            older.push(model);
        } else {
            models.push(model);
        }
    }
    if models.is_empty() && older.is_empty() {
        bail!("list_models answered with no models");
    }
    for model in pinned.into_iter().chain(older) {
        if !models.iter().any(|m| m.value == model.value) {
            models.push(model);
        }
    }
    Ok(catalog(models, default_efforts, Source::Cli))
}

fn parse_codex(out: &str) -> Result<Catalog> {
    let json: Value = serde_json::from_str(out).context("reading the Codex catalog")?;
    let mut listed: Vec<&Value> = json["models"]
        .as_array()
        .context("the Codex catalog has no models")?
        .iter()
        .filter(|m| m["visibility"] == "list")
        .collect();
    listed.sort_by_key(|m| m["priority"].as_i64().unwrap_or(i64::MAX));
    let models: Vec<Model> = listed
        .into_iter()
        .map(|m| {
            let value = text(&m["slug"]);
            let name = match text(&m["display_name"]) {
                name if name.is_empty() => value.clone(),
                name => name,
            };
            let description = text(&m["description"]);
            let age = ["Previous", "Legacy"]
                .into_iter()
                .find(|age| description.starts_with(age))
                .or((!m["upgrade"].is_null()).then_some("Legacy"));
            Model {
                efforts: m["supported_reasoning_levels"].as_array().map(|levels| {
                    levels
                        .iter()
                        .filter_map(|l| l["effort"].as_str().map(String::from))
                        .collect()
                }),
                folded: age.is_some(),
                hint: age.map_or_else(
                    || description.trim_end_matches('.').to_string(),
                    str::to_lowercase,
                ),
                value,
                name,
            }
        })
        .filter(|m| !m.value.is_empty())
        .collect();
    if models.is_empty() {
        bail!("the Codex catalog lists no models");
    }
    Ok(catalog(models, Vec::new(), Source::Cli))
}

/// Runs a program with `input` and returns what it printed, killing it and what
/// it started if it takes too long.
pub(crate) fn capture(
    program: &str,
    args: &[&str],
    input: &str,
    dir: &Path,
    limit: Duration,
) -> Result<String> {
    let (target, leading) = crate::platform::launch_target(program);
    let (mut child, tree) = crate::platform::spawn_tree(
        Command::new(target)
            .args(leading)
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
    )?;
    // Small enough for the pipe's buffer; a program that exits early is judged
    // by what it printed.
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let mut stdout = child.stdout.take().context("no output pipe")?;
    let (send, done) = mpsc::channel();
    std::thread::spawn(move || {
        let mut out = String::new();
        let read = stdout.read_to_string(&mut out);
        let _ = send.send(read.map(|_| out));
    });
    let out = done.recv_timeout(limit);
    if out.is_err() {
        tree.kill(&mut child);
    }
    let status = child.wait()?;
    let out = out.context("timed out")??;
    if !status.success() {
        bail!("{program} exited with {status}");
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_models_claude_lists() {
        let out = concat!(
            "{\"type\":\"system\"}\n",
            "not json\n",
            r#"{"type":"control_response","response":{"subtype":"success","request_id":"models","response":{"models":["#,
            r#"{"value":"default","resolvedModel":"claude-opus-9","displayName":"Default","supportsEffort":true,"supportedEffortLevels":["low","high"]},"#,
            r#"{"value":"opus","resolvedModel":"claude-opus-9","displayName":"Opus 9","supportsEffort":true,"supportedEffortLevels":["low","max"]},"#,
            r#"{"value":"claude-fable-9[1m]","resolvedModel":"claude-fable-9","displayName":"Fable"},"#,
            r#"{"value":"claude-haiku-4","resolvedModel":"claude-haiku-4","displayName":"Haiku 4"},"#,
            r#"{"value":"opusplan","resolvedModel":"claude-sonnet-9","displayName":"Opus Plan Mode"}"#,
            "]}}}\n",
        );
        let listed = parse_claude(out).unwrap();
        assert_eq!(listed.source, Source::Cli);
        assert_eq!(listed.default_efforts, ["low", "high"]);
        let rows: Vec<_> = listed
            .models
            .iter()
            .map(|m| (m.value.as_str(), m.name.as_str(), m.folded))
            .collect();
        assert_eq!(
            rows,
            [
                ("opus", "Opus 9", false),
                ("claude-fable-9[1m]", "Fable", false),
                ("opusplan", "Opus Plan Mode", false),
                ("claude-opus-9", "Opus 9", true),
                ("claude-haiku-4", "Haiku 4", true),
            ]
        );
        assert_eq!(listed.models[0].efforts.as_deref().unwrap(), ["low", "max"]);
        // The CLI says which models take an effort, so this one takes none.
        assert_eq!(listed.models[4].efforts, Some(Vec::new()));
    }

    #[test]
    fn an_answer_without_models_is_not_a_list() {
        assert!(parse_claude("").is_err());
        let refused = r#"{"type":"control_response","response":{"subtype":"error","request_id":"models","error":"unknown"}}"#;
        assert!(parse_claude(refused).is_err());
        assert!(parse_codex("{}").is_err());
        assert!(parse_codex(r#"{"models":[]}"#).is_err());
    }

    #[test]
    fn reads_the_codex_catalog_by_priority_and_folds_old_models() {
        let out = r#"{"models":[
            {"slug":"b","display_name":"B","description":"Legacy model.","visibility":"list","priority":3,"upgrade":null},
            {"slug":"a","display_name":"A","description":"Fast and cheap.","visibility":"list","priority":1,
             "supported_reasoning_levels":[{"effort":"low"},{"effort":"ultra"}]},
            {"slug":"hidden","visibility":"hide","priority":0},
            {"slug":"c","description":"Once the best.","visibility":"list","priority":2,"upgrade":{"model":"a"}}
        ]}"#;
        let listed = parse_codex(out).unwrap();
        let rows: Vec<_> = listed
            .models
            .iter()
            .map(|m| (m.value.as_str(), m.name.as_str(), m.hint.as_str(), m.folded))
            .collect();
        assert_eq!(
            rows,
            [
                ("a", "A", "Fast and cheap", false),
                ("c", "c", "legacy", true),
                ("b", "B", "legacy", true),
            ]
        );
        assert_eq!(
            listed.models[0].efforts.as_deref().unwrap(),
            ["low", "ultra"]
        );
        assert_eq!(listed.models[1].efforts, None);
    }

    #[test]
    fn a_missing_cli_is_told_apart_from_one_that_fails() {
        let dir = tempfile::tempdir().unwrap();
        let programs = |claude: &str, codex: &str| Programs {
            claude: claude.into(),
            codex: codex.into(),
            ..Programs::default()
        };
        let gone = list(
            AgentKind::Codex,
            &programs("x", "/nonexistent/codex"),
            dir.path(),
        );
        assert_eq!(gone.source, Source::Missing);
        assert!(gone.models.is_empty() && gone.problem.unwrap().contains("not found"));
        let failed = list(AgentKind::Claude, &programs("false", "x"), dir.path());
        assert_eq!(failed.source, Source::BuiltIn);
        let values: Vec<_> = failed.models.iter().map(|m| m.value.as_str()).collect();
        assert_eq!(values, ["fable", "opus", "sonnet", "haiku"]);
    }
}

#[cfg(test)]
mod new_provider_tests {
    use super::*;

    #[test]
    fn parses_opencode_models() {
        let listed =
            parse_opencode("opencode-go/deepseek-v4.1-flash\nanthropic/claude-sonnet-4-5\n")
                .unwrap();
        assert_eq!(listed.models.len(), 2);
        assert_eq!(listed.models[0].value, "opencode-go/deepseek-v4.1-flash");
        assert_eq!(listed.models[0].name, "deepseek-v4.1-flash");
    }

    #[test]
    fn parses_antigravity_models_and_efforts() {
        let listed = parse_antigravity(
            "gemini-4-hydrogen-high\tGemini 4 Hydrogen (High)\nFetching available models...\n",
        )
        .unwrap();
        assert_eq!(listed.models.len(), 1);
        assert_eq!(listed.models[0].value, "gemini-4-hydrogen-high");
        assert_eq!(listed.models[0].name, "Gemini 4 Hydrogen (High)");
        assert_eq!(
            listed.default_efforts,
            ["none", "low", "medium", "high", "xhigh", "max"]
        );
    }
}
