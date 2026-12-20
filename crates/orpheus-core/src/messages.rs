//! Messages between agents and the text delivered to the recipient's terminal.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageKind {
    Question,
    Reply,
    /// Passes the work on: always opens a new session on the recipient.
    Handoff,
    #[default]
    Note,
    /// A worker's report; only `orpheus worker done` sends it.
    WorkerDone,
    /// A worker stopped without reporting.
    Escalation,
}

impl MessageKind {
    pub fn as_str(self) -> &'static str {
        match self {
            MessageKind::Question => "question",
            MessageKind::Reply => "reply",
            MessageKind::Handoff => "handoff",
            MessageKind::Note => "note",
            MessageKind::WorkerDone => "worker_done",
            MessageKind::Escalation => "escalation",
        }
    }

    /// What a worker sends up to its coordinator.
    pub fn is_report(self) -> bool {
        matches!(self, MessageKind::WorkerDone | MessageKind::Escalation)
    }
}

impl FromStr for MessageKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "question" => Ok(Self::Question),
            "reply" => Ok(Self::Reply),
            "handoff" => Ok(Self::Handoff),
            "note" => Ok(Self::Note),
            "worker_done" => Ok(Self::WorkerDone),
            "escalation" => Ok(Self::Escalation),
            other => Err(format!("unknown message type: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub id: i64,
    pub thread: String,
    pub from_agent: String,
    pub from_name: String,
    pub to_agent: String,
    pub to_name: String,
    pub kind: MessageKind,
    pub subject: String,
    pub body: String,
    pub created_at: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SendRequest {
    /// `bot:<name>` or `agent:<id>`. Empty on a reply: whoever asked last.
    #[serde(default)]
    pub to: String,
    #[serde(default)]
    pub kind: MessageKind,
    #[serde(default)]
    pub subject: String,
    pub body: String,
    /// On a handoff, creates a worktree with this branch for the recipient.
    #[serde(default)]
    pub worktree: Option<String>,
}

impl Message {
    pub fn delivery_text(&self) -> String {
        let mut text = format!(
            "[Orpheus] {} from {}{}\n\n{}",
            self.kind.as_str(),
            self.from_name,
            if self.subject.is_empty() {
                String::new()
            } else {
                format!(" — {}", self.subject)
            },
            self.body
        );
        if self.kind == MessageKind::Question {
            text.push_str(&format!(
                "\n\nReply with: orpheus send --type reply --to agent:{} --body \"...\"",
                self.from_agent
            ));
        }
        sanitize(&text)
    }
}

/// Strips control characters: the text is pasted into another agent's terminal and an
/// ESC in it could break out of the paste and type commands.
pub fn sanitize(text: &str) -> String {
    text.chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_control_characters() {
        assert_eq!(sanitize("a\x1b[201~b\r\nc\x03"), "a[201~b\nc");
    }
}
