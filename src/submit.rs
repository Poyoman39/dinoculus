use serde::Serialize;
use serde_json::{Value, json};

use crate::diff::{DiffLine, Side, get_line_position};

pub struct DraftComment<'a> {
    pub path: &'a str,
    pub lines: &'a [DiffLine],
    pub body: &'a str,
}

#[derive(Serialize)]
pub struct DraftReply<'a> {
    pub thread: &'a str,
    pub body: &'a str,
}

#[derive(Serialize)]
struct SubmittedComment<'a> {
    path: &'a str,
    line: Option<u32>,
    side: Side,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_side: Option<Side>,
    quote: String,
    body: &'a str,
}

pub fn build_submission<'a>(
    event: Option<&str>,
    body: Option<&str>,
    comments: impl IntoIterator<Item = DraftComment<'a>>,
    replies: impl IntoIterator<Item = DraftReply<'a>>,
) -> Value {
    json!({
        "event": event,
        "body": body,
        "comments": comments.into_iter().filter_map(build_comment).collect::<Vec<_>>(),
        "replies": replies.into_iter().collect::<Vec<_>>(),
    })
}

fn build_comment(comment: DraftComment) -> Option<SubmittedComment> {
    let first = comment.lines.first()?;
    let (side, line) = get_line_position(comment.lines.last()?);
    let (start_side, start_line) = if comment.lines.len() > 1 {
        let (start_side, start_line) = get_line_position(first);
        (Some(start_side), start_line)
    } else {
        (None, None)
    };
    let quote = comment
        .lines
        .iter()
        .map(|line| line.text.as_ref())
        .collect::<Vec<&str>>()
        .join("\n");
    Some(SubmittedComment {
        path: comment.path,
        line,
        side,
        start_line,
        start_side,
        quote,
        body: comment.body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::LineKind;

    #[test]
    fn builds_sided_comments_and_replies() {
        let added = DiffLine {
            kind: LineKind::Added,
            old: None,
            new: Some(12),
            text: "    let x = 1;".into(),
            changes: Vec::new(),
        };
        let removed = DiffLine {
            kind: LineKind::Removed,
            old: Some(40),
            new: None,
            text: "fn legacy() {}".into(),
            changes: Vec::new(),
        };
        let range = [
            DiffLine {
                kind: LineKind::Removed,
                old: Some(7),
                new: None,
                text: "old();".into(),
                changes: Vec::new(),
            },
            DiffLine {
                kind: LineKind::Added,
                old: None,
                new: Some(7),
                text: "new();".into(),
                changes: Vec::new(),
            },
            DiffLine {
                kind: LineKind::Context,
                old: Some(8),
                new: Some(8),
                text: "end();".into(),
                changes: Vec::new(),
            },
        ];
        let submission = build_submission(
            Some("REQUEST_CHANGES"),
            Some("Looks good overall"),
            [
                DraftComment {
                    path: "src/a.rs",
                    lines: &[added],
                    body: "use a\nconst",
                },
                DraftComment {
                    path: "src/b.rs",
                    lines: &[removed],
                    body: "Keep it",
                },
                DraftComment {
                    path: "src/c.rs",
                    lines: &range,
                    body: "Merge these",
                },
            ],
            [DraftReply {
                thread: "PRRT_xxx",
                body: "Fixed in abc123",
            }],
        );
        assert_eq!(
            submission,
            json!({
                "event": "REQUEST_CHANGES",
                "body": "Looks good overall",
                "comments": [
                    { "path": "src/a.rs", "line": 12, "side": "RIGHT", "quote": "    let x = 1;", "body": "use a\nconst" },
                    { "path": "src/b.rs", "line": 40, "side": "LEFT", "quote": "fn legacy() {}", "body": "Keep it" },
                    { "path": "src/c.rs", "start_line": 7, "start_side": "LEFT", "line": 8, "side": "RIGHT", "quote": "old();\nnew();\nend();", "body": "Merge these" },
                ],
                "replies": [
                    { "thread": "PRRT_xxx", "body": "Fixed in abc123" },
                ],
            })
        );
    }
}
