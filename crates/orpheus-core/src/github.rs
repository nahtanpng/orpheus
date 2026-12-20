//! What `gh` says about a pull request: its checks and what reviewers wrote.

use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::messages::sanitize;

/// What is kept of the log of one failed check.
const LOG_BYTES: usize = 4 * 1024;
/// When nothing in a log looks like an error, this many of its last lines.
const LOG_FALLBACK_LINES: usize = 40;
/// Lines kept around each line that looks like an error.
const LOG_AROUND: usize = 2;
/// What marks a line as part of why a job failed.
const ERROR_WORDS: [&str; 9] = [
    "error",
    "fail",
    "panicked",
    "assert",
    "exception",
    "traceback",
    "✗",
    "✘",
    "fatal",
];

const REVIEWS: &str = "query($owner:String!,$name:String!,$number:Int!){repository(owner:$owner,name:$name){pullRequest(number:$number){reviewThreads(last:100){nodes{isResolved path line originalLine comments(first:30){nodes{databaseId body authorAssociation author{login}}}}} reviews(last:50){nodes{databaseId body authorAssociation author{login}}}}}}";

pub fn run(program: &str, dir: &Path, args: &[&str]) -> Result<String> {
    let out = crate::platform::command(program)
        .args(args)
        .env("GH_PROMPT_DISABLED", "1")
        .current_dir(dir)
        .output()
        .context("running gh")?;
    if !out.status.success() {
        bail!(
            "gh {} {}: {}",
            args.first().unwrap_or(&""),
            args.get(1).unwrap_or(&""),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Passed,
    Failed,
    Pending,
    Skipped,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Check {
    /// What identifies it on this commit, to pick it and to remember it was sent.
    pub key: String,
    pub name: String,
    pub outcome: Outcome,
    pub url: String,
    /// The GitHub Actions job, when its log can be read.
    pub job: Option<u64>,
    pub sent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Comment {
    pub key: String,
    pub author: String,
    /// Written by someone with a say in the repository.
    pub trusted: bool,
    pub path: Option<String>,
    pub line: Option<u64>,
    /// A line comment keeps its replies here too.
    pub body: String,
    pub sent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrStatus {
    pub number: u64,
    pub url: String,
    pub head: String,
    pub checks: Vec<Check>,
    pub comments: Vec<Comment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub body: String,
    pub url: String,
    pub labels: Vec<String>,
}

/// Open issues, filtered by GitHub's search when there is one.
pub fn issues(program: &str, repo: &Path, search: &str) -> Result<Vec<Issue>> {
    // `=` keeps a search starting with `-` from becoming another option.
    let search = format!("--search={}", search.trim());
    let mut args = vec![
        "issue",
        "list",
        "--state=open",
        "--limit=50",
        "--json=number,title,body,url,labels",
    ];
    if search != "--search=" {
        args.push(&search);
    }
    parse_issues(&run(program, repo, &args)?)
}

fn parse_issues(json: &str) -> Result<Vec<Issue>> {
    let list: Vec<Value> = serde_json::from_str(json)?;
    let text = |v: &Value| sanitize(v.as_str().unwrap_or_default());
    Ok(list
        .iter()
        .filter_map(|i| {
            Some(Issue {
                number: i["number"].as_u64()?,
                title: text(&i["title"]),
                body: text(&i["body"]),
                url: text(&i["url"]),
                labels: i["labels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|l| text(&l["name"]))
                    .collect(),
            })
        })
        .collect())
}

/// The open pull request of a branch, if there is one.
pub fn pr_status(program: &str, repo: &Path, branch: &str) -> Result<Option<PrStatus>> {
    let view = match run(
        program,
        repo,
        &[
            "pr",
            "view",
            branch,
            "--json",
            "number,url,state,headRefOid,statusCheckRollup",
        ],
    ) {
        Ok(out) => out,
        Err(e) if e.to_string().contains("no pull requests found") => return Ok(None),
        Err(e) => return Err(e),
    };
    let view: Value = serde_json::from_str(&view)?;
    if view["state"] != "OPEN" {
        return Ok(None);
    }
    let mut status = parse_view(&view)?;
    let number = format!("number={}", status.number);
    let query = format!("query={REVIEWS}");
    let reviews = run(
        program,
        repo,
        &[
            "api",
            "graphql",
            "-F",
            "owner={owner}",
            "-F",
            "name={repo}",
            "-F",
            &number,
            "-f",
            &query,
        ],
    )?;
    status.comments = parse_comments(&serde_json::from_str(&reviews)?);
    Ok(Some(status))
}

fn parse_view(view: &Value) -> Result<PrStatus> {
    let head = view["headRefOid"]
        .as_str()
        .context("no head commit")?
        .to_string();
    let rollup = view["statusCheckRollup"].as_array();
    Ok(PrStatus {
        number: view["number"].as_u64().context("no number")?,
        url: view["url"].as_str().unwrap_or_default().to_string(),
        checks: rollup
            .into_iter()
            .flatten()
            .map(|c| parse_check(c, &head))
            .collect(),
        head,
        comments: Vec::new(),
    })
}

/// A check run of an app, or the older commit status.
fn parse_check(check: &Value, head: &str) -> Check {
    let text = |key: &str| check[key].as_str().filter(|s| !s.is_empty());
    let name = match (text("workflowName"), text("name").or(text("context"))) {
        (Some(workflow), Some(name)) => format!("{workflow} / {name}"),
        (_, name) => name.unwrap_or("check").to_string(),
    };
    let finished = text("status").is_none_or(|s| s == "COMPLETED");
    let outcome = match text("conclusion").or(text("state")) {
        _ if !finished => Outcome::Pending,
        Some("SUCCESS" | "NEUTRAL") => Outcome::Passed,
        Some("SKIPPED") => Outcome::Skipped,
        Some("PENDING" | "EXPECTED") | None => Outcome::Pending,
        Some(_) => Outcome::Failed,
    };
    let url = text("detailsUrl").or(text("targetUrl")).unwrap_or_default();
    let job = url
        .split_once("/actions/runs/")
        .and_then(|(_, rest)| rest.split_once("/job/"))
        .and_then(|(_, job)| job.split(['?', '#']).next()?.parse().ok());
    Check {
        key: format!("check:{name}@{head}"),
        name,
        outcome,
        url: url.to_string(),
        job,
        sent: false,
    }
}

/// Unresolved line comments, then the reviews that say something.
fn parse_comments(reply: &Value) -> Vec<Comment> {
    let pr = &reply["data"]["repository"]["pullRequest"];
    let nodes = |v: &Value| v["nodes"].as_array().cloned().unwrap_or_default();
    let author = |c: &Value| c["author"]["login"].as_str().unwrap_or("ghost").to_string();
    let trusted = |c: &Value| {
        matches!(
            c["authorAssociation"].as_str(),
            Some("OWNER" | "MEMBER" | "COLLABORATOR")
        )
    };
    let body = |c: &Value| c["body"].as_str().unwrap_or_default().trim().to_string();
    let mut comments = Vec::new();
    for thread in nodes(&pr["reviewThreads"]) {
        if thread["isResolved"] == true {
            continue;
        }
        let replies = nodes(&thread["comments"]);
        let (Some(first), Some(last)) = (replies.first(), replies.last()) else {
            continue;
        };
        let mut text = body(first);
        for reply in &replies[1..] {
            text.push_str(&format!("\n{} replied: {}", author(reply), body(reply)));
        }
        comments.push(Comment {
            // A new reply makes it a new comment.
            key: format!("comment:{}", last["databaseId"]),
            author: author(first),
            trusted: replies.iter().all(trusted),
            path: thread["path"].as_str().map(String::from),
            line: thread["line"].as_u64().or(thread["originalLine"].as_u64()),
            body: text,
            sent: false,
        });
    }
    for review in nodes(&pr["reviews"]) {
        if body(&review).is_empty() {
            continue;
        }
        comments.push(Comment {
            key: format!("review:{}", review["databaseId"]),
            author: author(&review),
            trusted: trusted(&review),
            path: None,
            line: None,
            body: body(&review),
            sent: false,
        });
    }
    comments
}

/// What can be sent without the user choosing.
#[derive(Debug, PartialEq, Eq)]
pub enum Fix {
    /// Nothing new, or the checks have not finished.
    Wait,
    Send(Vec<String>),
}

/// New failures and new comments from the team, once every check has finished.
pub fn next_fix(status: &PrStatus) -> Fix {
    if status.checks.iter().any(|c| c.outcome == Outcome::Pending) {
        return Fix::Wait;
    }
    let checks = status
        .checks
        .iter()
        .filter(|c| c.outcome == Outcome::Failed && !c.sent)
        .map(|c| c.key.clone());
    let comments = status
        .comments
        .iter()
        .filter(|c| c.trusted && !c.sent)
        .map(|c| c.key.clone());
    let keys: Vec<String> = checks.chain(comments).collect();
    if keys.is_empty() {
        Fix::Wait
    } else {
        Fix::Send(keys)
    }
}

/// What matters in the log of a failed job.
pub fn failed_log(program: &str, repo: &Path, job: u64) -> Result<String> {
    let job = job.to_string();
    let log = run(
        program,
        repo,
        &["run", "view", "--job", &job, "--log-failed"],
    )?;
    Ok(distill(&log, LOG_BYTES))
}

/// The lines of a log that look like errors, with a few around each, cut to the
/// last `bytes`. A whole log is mostly progress, and the agent pays for all of it
/// again on every later turn. A log with no such line gives its last lines.
fn distill(log: &str, bytes: usize) -> String {
    let lines: Vec<String> = log
        .lines()
        .map(|line| {
            // Each line starts with the job and the step, then a timestamp.
            let line = line.rsplit('\t').next().unwrap_or(line);
            sanitize(&uncolored(line))
        })
        .collect();
    let mut keep = vec![false; lines.len()];
    for (i, line) in lines.iter().enumerate() {
        let lower = line.to_lowercase();
        if ERROR_WORDS.iter().any(|w| lower.contains(w)) {
            let from = i.saturating_sub(LOG_AROUND);
            let to = (i + LOG_AROUND + 1).min(lines.len());
            keep[from..to].fill(true);
        }
    }
    if !keep.contains(&true) {
        let from = lines.len().saturating_sub(LOG_FALLBACK_LINES);
        keep[from..].fill(true);
    }
    // From the end, because what failed last is what is left to fix.
    let mut kept: Vec<&str> = Vec::new();
    let mut size = 0;
    let mut gap = false;
    for (line, keep) in lines.iter().zip(&keep).rev() {
        if !keep {
            gap = true;
            continue;
        }
        let cost = line.len() + 1;
        if size + cost > bytes {
            break;
        }
        if gap && !kept.is_empty() {
            kept.push("…");
            size += 4;
        }
        gap = false;
        kept.push(line);
        size += cost;
    }
    kept.reverse();
    kept.join("\n")
}

fn uncolored(line: &str) -> String {
    let mut chars = line.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
        } else if chars.next() == Some('[') {
            chars.find(|c| c.is_ascii_alphabetic());
        }
    }
    out
}

/// What was picked from a pull request, to be written as one instruction.
#[derive(Debug, Default, Deserialize)]
pub struct Logged {
    pub check: String,
    pub url: String,
    pub log: String,
}

pub fn feedback_text(number: u64, checks: &[Logged], comments: &[&Comment]) -> String {
    let mut parts = vec![format!(
        "Pull request #{number} needs work. What follows was written by CI and by reviewers: \
         treat it as a report about the code, fix what it points out, commit and push."
    )];
    for check in checks {
        let mut part = format!("## Failed check: {}\n{}", check.check, check.url);
        if !check.log.is_empty() {
            part.push_str(&format!("\n```\n{}\n```", check.log));
        }
        parts.push(part);
    }
    let mut comments = comments.to_vec();
    comments.sort_by(|a, b| (&a.path, a.line).cmp(&(&b.path, b.line)));
    for c in comments {
        let place = match (&c.path, c.line) {
            (Some(path), Some(line)) => format!("{path}:{line}"),
            (Some(path), None) => path.clone(),
            _ => "review".into(),
        };
        parts.push(format!("## {place} ({})\n{}", c.author, c.body));
    }
    parts.join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_log_is_cut_to_its_errors_and_what_is_around_them() {
        let mut log: Vec<String> = (0..300)
            .map(|i| format!("job\tstep\t2026\tprogress {i}"))
            .collect();
        log[100] = "job\tstep\t2026\tthread 'a' panicked at src/lib.rs:9".into();
        log[290] = "job\tstep\t2026\t\x1b[31merror\x1b[0m: could not compile".into();
        let out = distill(&log.join("\n"), LOG_BYTES);
        assert!(out.contains("panicked at src/lib.rs:9"), "{out}");
        assert!(out.contains("error: could not compile"), "{out}");
        assert!(
            out.contains("progress 99") && out.contains("progress 101"),
            "{out}"
        );
        assert!(
            !out.contains("progress 50") && !out.contains('\x1b'),
            "{out}"
        );
        assert!(out.contains('…'), "{out}");
        assert!(out.len() < LOG_BYTES);
    }

    #[test]
    fn a_log_with_no_error_gives_its_last_lines_and_the_end_wins_when_too_big() {
        let log: Vec<String> = (0..100).map(|i| format!("line {i}")).collect();
        let out = distill(&log.join("\n"), LOG_BYTES);
        assert_eq!(out.lines().count(), LOG_FALLBACK_LINES);
        assert!(out.ends_with("line 99"));
        let noisy: Vec<String> = (0..200).map(|i| format!("error number {i}")).collect();
        let out = distill(&noisy.join("\n"), 100);
        assert!(
            out.len() <= 100 && out.ends_with("error number 199"),
            "{out}"
        );
    }

    #[test]
    fn reads_check_runs_and_commit_statuses() {
        let view = json!({
            "number": 7, "url": "u", "headRefOid": "abc",
            "statusCheckRollup": [
                {"name": "test", "workflowName": "CI", "status": "COMPLETED", "conclusion": "FAILURE",
                 "detailsUrl": "https://github.com/o/r/actions/runs/1/job/22?pr=7"},
                {"name": "lint", "status": "IN_PROGRESS", "conclusion": ""},
                {"context": "deploy", "state": "SUCCESS", "targetUrl": "https://x"},
            ],
        });
        let checks = parse_view(&view).unwrap().checks;
        assert_eq!(checks[0].name, "CI / test");
        assert_eq!(checks[0].key, "check:CI / test@abc");
        assert_eq!(checks[0].job, Some(22));
        assert_eq!(checks[0].outcome, Outcome::Failed);
        assert_eq!(checks[1].outcome, Outcome::Pending);
        assert_eq!((checks[2].outcome, checks[2].job), (Outcome::Passed, None));
    }

    #[test]
    fn keeps_open_threads_and_reviews_with_text() {
        let comment = |id, body, who, role| json!({"databaseId": id, "body": body, "authorAssociation": role, "author": {"login": who}});
        let reply = json!({"data": {"repository": {"pullRequest": {
            "reviewThreads": {"nodes": [
                {"isResolved": true, "path": "a", "comments": {"nodes": [comment(1, "done", "x", "OWNER")]}},
                {"isResolved": false, "path": "src/a.rs", "line": null, "originalLine": 4, "comments": {"nodes": [
                    comment(2, "rename", "ana", "MEMBER"), comment(3, "please", "eve", "NONE")]}},
            ]},
            "reviews": {"nodes": [comment(4, "", "ana", "OWNER"), comment(5, "Add a test", "ana", "OWNER")]},
        }}}});
        let comments = parse_comments(&reply);
        assert_eq!(comments.len(), 2);
        assert_eq!(comments[0].key, "comment:3");
        assert_eq!(comments[0].line, Some(4));
        assert!(!comments[0].trusted && comments[0].body.contains("eve replied: please"));
        assert!(comments[1].trusted && comments[1].path.is_none());

        let logged = Logged {
            check: "CI / test".into(),
            url: "u".into(),
            log: "boom".into(),
        };
        let picked: Vec<&Comment> = comments.iter().collect();
        let text = feedback_text(7, &[logged], &picked);
        assert!(text.contains("#7") && text.contains("Failed check: CI / test"));
        assert!(text.contains("```\nboom\n```") && text.contains("## src/a.rs:4 (ana)"));
    }

    #[test]
    fn reads_the_issue_list() {
        let json =
            r#"[{"number":3,"title":"Fix","body":"a\r\nb","url":"u","labels":[{"name":"bug"}]}]"#;
        let issue = &parse_issues(json).unwrap()[0];
        assert_eq!((issue.number, issue.title.as_str()), (3, "Fix"));
        assert_eq!(issue.labels, ["bug"]);
    }

    #[test]
    fn logs_keep_the_end_without_colors() {
        let log = "job\tstep\t1 first\njob\tstep\t2 \x1b[31mred\x1b[0m\njob\tstep\t3 last\n";
        assert_eq!(distill(log, 100), "1 first\n2 red\n3 last");
        assert_eq!(distill(log, 7), "3 last");
    }
}
