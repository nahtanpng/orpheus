//! Questions an agent asks that can be answered without opening the terminal.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Above this the detail is cut and the interface doesn't offer "Allow".
const MAX_DETAIL: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuestionKind {
    Permission,
    Choice,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Question {
    /// Keeps an answer from landing on a request other than the one the user saw.
    pub id: String,
    pub kind: QuestionKind,
    pub text: String,
    /// The whole command or file.
    pub detail: String,
    pub options: Vec<String>,
    /// `false` when the detail had to be cut.
    pub complete: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Answer {
    pub question_id: String,
    #[serde(default)]
    pub allow: Option<bool>,
    #[serde(default)]
    pub choice: Option<usize>,
    /// Free text: reason for denying, or an answer outside the options.
    #[serde(default)]
    pub message: Option<String>,
    /// Don't answer: let the agent show its own dialog in the terminal. Needed
    /// with Codex, which shows nothing while the hook waits.
    #[serde(default)]
    pub release: bool,
}

/// Builds the question from a `PermissionRequest`. `None` when only the
/// terminal knows how to answer (several questions at once or multiple choice).
pub fn from_request(id: String, tool: &str, input: &Value) -> Option<Question> {
    if tool == "AskUserQuestion" {
        let list = input["questions"].as_array()?;
        let [q] = list.as_slice() else { return None };
        if q["multiSelect"].as_bool() == Some(true) {
            return None;
        }
        let options: Vec<String> = q["options"]
            .as_array()?
            .iter()
            .filter_map(|o| o["label"].as_str().map(String::from))
            .collect();
        if options.is_empty() {
            return None;
        }
        return Some(Question {
            id,
            kind: QuestionKind::Choice,
            text: q["question"].as_str()?.to_string(),
            detail: String::new(),
            options,
            complete: true,
        });
    }
    // Approving a plan shows its own dialog, with more than two outcomes.
    if tool == "ExitPlanMode" {
        return None;
    }
    let detail = match (tool, input["command"].as_str()) {
        ("Bash" | "apply_patch", Some(command)) => command.to_string(),
        _ => serde_json::to_string_pretty(input).unwrap_or_default(),
    };
    let complete = detail.chars().count() <= MAX_DETAIL;
    Some(Question {
        id,
        kind: QuestionKind::Permission,
        text: format!("Can I use {tool}?"),
        detail: detail.chars().take(MAX_DETAIL).collect(),
        options: Vec::new(),
        complete,
    })
}

/// The decision the hook returns to Claude.
pub fn decision(question: &Question, input: &Value, answer: &Answer) -> Option<Value> {
    let decision = match question.kind {
        QuestionKind::Permission => match answer.allow? {
            true if question.complete => json!({ "behavior": "allow" }),
            true => return None,
            false => json!({
                "behavior": "deny",
                "message": answer.message.clone().unwrap_or_else(|| "The user denied it.".into()),
            }),
        },
        QuestionKind::Choice => {
            let chosen = match (answer.choice, &answer.message) {
                (Some(i), _) => question.options.get(i)?.clone(),
                (None, Some(text)) => text.clone(),
                (None, None) => return None,
            };
            let mut updated = input.clone();
            updated["answers"] = json!({ question.text.clone(): chosen });
            json!({ "behavior": "allow", "updatedInput": updated })
        }
    };
    Some(json!({
        "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(allow: Option<bool>, choice: Option<usize>) -> Answer {
        Answer {
            question_id: "q".into(),
            allow,
            choice,
            message: None,
            release: false,
        }
    }

    #[test]
    fn permission_shows_the_whole_command() {
        let input = json!({ "command": "rm -rf build && make", "description": "clean" });
        let q = from_request("q".into(), "Bash", &input).unwrap();
        assert_eq!(q.detail, "rm -rf build && make");
        let out = decision(&q, &input, &answer(Some(true), None)).unwrap();
        assert_eq!(out["hookSpecificOutput"]["decision"]["behavior"], "allow");
    }

    #[test]
    fn a_cut_command_cannot_be_allowed() {
        let input = json!({ "command": "x".repeat(MAX_DETAIL + 1) });
        let q = from_request("q".into(), "Bash", &input).unwrap();
        assert!(!q.complete);
        assert!(decision(&q, &input, &answer(Some(true), None)).is_none());
        assert!(decision(&q, &input, &answer(Some(false), None)).is_some());
    }

    #[test]
    fn choice_fills_the_answers() {
        let input = json!({ "questions": [{ "question": "Color?", "options": [{ "label": "blue" }, { "label": "green" }] }] });
        let q = from_request("q".into(), "AskUserQuestion", &input).unwrap();
        let out = decision(&q, &input, &answer(None, Some(1))).unwrap();
        let updated = &out["hookSpecificOutput"]["decision"]["updatedInput"];
        assert_eq!(updated["answers"]["Color?"], "green");
        assert!(decision(&q, &input, &answer(None, Some(5))).is_none());
    }
}
