use serde_json::{Value, json};

use crate::diff::{DiffLine, LineKind};

pub struct DraftComment<'a> {
    pub path: &'a str,
    pub lines: &'a [DiffLine],
    pub body: &'a str,
}

pub struct DraftReply<'a> {
    pub thread: &'a str,
    pub body: &'a str,
}

pub fn build_submission<'a>(
    event: Option<&str>,
    body: Option<&str>,
    comments: impl IntoIterator<Item = DraftComment<'a>>,
    replies: impl IntoIterator<Item = DraftReply<'a>>,
    resolve: impl IntoIterator<Item = &'a str>,
) -> Value {
    json!({
        "event": event,
        "body": body,
        "comments": comments.into_iter().map(build_comment).collect::<Vec<Value>>(),
        "replies": replies
            .into_iter()
            .map(|reply| json!({ "thread": reply.thread, "body": reply.body }))
            .collect::<Vec<Value>>(),
        "resolve": resolve.into_iter().collect::<Vec<&str>>(),
    })
}

fn describe_side(line: &DiffLine) -> (&'static str, Option<u32>) {
    match line.kind {
        LineKind::Removed => ("LEFT", line.old),
        LineKind::Added | LineKind::Context => ("RIGHT", line.new),
    }
}

fn build_comment(comment: DraftComment) -> Value {
    let (side, line) = describe_side(&comment.lines[comment.lines.len() - 1]);
    let quote = comment
        .lines
        .iter()
        .map(|line| line.text.as_ref())
        .collect::<Vec<&str>>()
        .join("\n");
    let start = (comment.lines.len() > 1)
        .then(|| describe_side(&comment.lines[0]))
        .map(|(start_side, start_line)| {
            [
                ("start_line", json!(start_line)),
                ("start_side", json!(start_side)),
            ]
        });
    let fields = [
        ("path", json!(comment.path)),
        ("line", json!(line)),
        ("side", json!(side)),
        ("quote", json!(quote)),
        ("body", json!(comment.body)),
    ];
    Value::Object(
        fields
            .into_iter()
            .chain(start.into_iter().flatten())
            .map(|(key, value)| (key.to_string(), value))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
            ["PRRT_yyy"],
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
                "resolve": ["PRRT_yyy"],
            })
        );
    }
}
