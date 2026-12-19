use std::collections::{BTreeMap, BTreeSet};
use std::io::{Write, stdout};

use gpui::{
    Context, Corners, Div, Focusable, FontWeight, Pixels, Stateful, Window, div, prelude::*, px,
    rgb, rgba,
};
use serde::Serialize;
use serde_json::{Value, json};

use crate::button::{ButtonSize, Segment, render_button, render_segmented, render_small_button};
use crate::command::{TIMEOUT, run_shell};
use crate::diff::{DiffLine, LineRef, Side, get_line_position, get_raw_text};
use crate::drafts::{Drafts, write_drafts};
use crate::review::comments::Comment;
use crate::review::{ReviewView, create_comment_input, slice_lines};
use crate::spinner::{SpinnerSize, render_spinner};
use crate::text_zoom::scaled_px;
use crate::theme::{self, Palette};
use crate::window_chrome;

pub struct SentComment<'a> {
    pub diff: Option<&'a str>,
    pub path: &'a str,
    pub lines: &'a [DiffLine],
    pub body: &'a str,
}

#[derive(Serialize)]
pub struct SentReply<'a> {
    pub thread: &'a str,
    pub body: &'a str,
}

#[derive(Serialize)]
struct SubmittedComment<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    diff: Option<&'a str>,
    path: &'a str,
    line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    side: Option<Side>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    start_side: Option<Side>,
    quote: String,
    body: &'a str,
}

pub fn build_submission<'a>(
    folder: bool,
    event: Option<&str>,
    body: Option<&str>,
    comments: impl IntoIterator<Item = SentComment<'a>>,
    replies: impl IntoIterator<Item = SentReply<'a>>,
    resolve: impl IntoIterator<Item = &'a str>,
) -> Value {
    json!({
        "event": event,
        "body": body,
        "comments": comments
            .into_iter()
            .filter_map(|comment| build_comment(comment, folder))
            .collect::<Vec<_>>(),
        "replies": replies.into_iter().collect::<Vec<_>>(),
        "resolve": resolve.into_iter().collect::<Vec<&str>>(),
    })
}

fn build_comment(comment: SentComment, folder: bool) -> Option<SubmittedComment> {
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
        .map(get_raw_text)
        .collect::<Vec<&str>>()
        .join("\n");
    Some(SubmittedComment {
        diff: comment.diff,
        path: comment.path,
        line,
        side: (!folder).then_some(side),
        start_line,
        start_side: start_side.filter(|_| !folder),
        quote,
        body: comment.body,
    })
}

struct OutputChoice {
    stdout: bool,
    submit: bool,
}

const OUTPUT_CHOICES: [OutputChoice; 3] = [
    OutputChoice {
        stdout: true,
        submit: true,
    },
    OutputChoice {
        stdout: true,
        submit: false,
    },
    OutputChoice {
        stdout: false,
        submit: true,
    },
];

impl ReviewView {
    pub fn choose_event(&mut self, event: usize, cx: &mut Context<Self>) {
        self.selected_event = event;
        cx.notify();
    }

    fn choose_output(&mut self, output: usize, cx: &mut Context<Self>) {
        self.selected_output = output;
        cx.notify();
    }

    fn find_output_choice(&self) -> Option<&OutputChoice> {
        (self.commands.submit.is_some() && self.commands.stdout)
            .then(|| &OUTPUT_CHOICES[self.selected_output])
    }

    fn find_submit_command(&self) -> Option<String> {
        self.commands
            .submit
            .clone()
            .filter(|_| self.find_output_choice().is_none_or(|choice| choice.submit))
    }

    pub fn open_submit_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_submit_modal("", window, cx);
    }

    pub fn show_submit_modal(
        &mut self,
        message: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_submit() {
            return;
        }
        let input = create_comment_input("Leave a comment (optional)", message, window, cx);
        window.focus(&input.read(cx).focus_handle(cx), cx);
        self.submit_modal = Some(input);
        self.save_drafts(cx);
        cx.notify();
    }

    pub fn close_submit_modal(&mut self, cx: &mut Context<Self>) {
        self.submit_modal = None;
        self.save_drafts(cx);
        cx.notify();
    }

    pub fn submit(&mut self, cx: &mut Context<Self>) {
        if !self.can_submit() {
            return;
        }
        let body = self
            .submit_modal
            .as_ref()
            .map(|modal| modal.read(cx).value().trim().to_string())
            .filter(|body| !body.is_empty());
        let comments = self.list_diffs().flat_map(|parts| {
            parts
                .comments
                .iter()
                .map(move |(anchor, comment)| SentComment {
                    diff: parts.name,
                    path: &parts.files[anchor.file].path,
                    lines: slice_lines(parts.files, comment.start, *anchor),
                    body: &comment.body,
                })
        });
        let replies = self
            .replies
            .iter()
            .map(|(thread, body)| SentReply { thread, body });
        let event = self
            .review
            .mode
            .events
            .get(self.selected_event)
            .map(String::as_str);
        let payload = build_submission(
            self.review.folder,
            event,
            body.as_deref(),
            comments,
            replies,
            self.resolves.iter().map(String::as_str),
        )
        .to_string();
        let sent_comments: Vec<BTreeMap<LineRef, Comment>> = self
            .list_diffs()
            .map(|parts| parts.comments.clone())
            .collect();
        let sent_replies = self.replies.clone();
        let sent_resolves = self.resolves.clone();
        let Some(command) = self.find_submit_command() else {
            println!("{payload}");
            stdout().flush().ok();
            if let Some(path) = self.drafts_path.as_deref() {
                write_drafts(path, &Drafts::default());
            }
            cx.quit();
            return;
        };
        let echoed = self
            .find_output_choice()
            .filter(|choice| choice.stdout)
            .map(|_| payload.clone());
        self.sending = true;
        self.save_drafts(cx);
        self.error = None;
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { run_shell(&command, Some(&payload), Some(TIMEOUT)) })
                .await;
            view.update(cx, |view, cx| {
                view.finish_submit(
                    result,
                    echoed,
                    sent_comments,
                    sent_replies,
                    sent_resolves,
                    cx,
                )
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn finish_submit(
        &mut self,
        result: Result<String, String>,
        echoed: Option<String>,
        sent_comments: Vec<BTreeMap<LineRef, Comment>>,
        sent_replies: BTreeMap<String, String>,
        sent_resolves: BTreeSet<String>,
        cx: &mut Context<Self>,
    ) {
        self.sending = false;
        match result {
            Ok(_) => {
                if let Some(payload) = echoed {
                    println!("{payload}");
                    stdout().flush().ok();
                }
                self.drop_sent_comments(&sent_comments);
                self.replies
                    .retain(|thread, body| sent_replies.get(thread) != Some(body));
                self.resolves
                    .retain(|thread| !sent_resolves.contains(thread));
                self.submit_modal = None;
                self.save_drafts(cx);
                cx.quit();
            }
            Err(error) => self.error = Some(error.into()),
        }
        cx.notify();
    }

    pub fn get_submit_label(&self) -> String {
        self.find_submit_command().map_or_else(
            || "Print to stdout".to_string(),
            |_| self.review.mode.submit_label.clone(),
        )
    }

    pub fn render_submit_modal(
        &self,
        palette: &Palette,
        radii: Corners<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let modal = self.submit_modal.as_ref()?;
        let segments: Vec<Segment> = self
            .review
            .mode
            .events
            .iter()
            .enumerate()
            .map(|(index, event)| Segment {
                label: describe_event(event).to_string().into(),
                selected: index == self.selected_event,
                on_click: Box::new(cx.listener(move |view, _, _, cx| view.choose_event(index, cx))),
            })
            .collect();
        let outputs = &self.review.mode.outputs;
        let output_labels = [
            format!("{} + {}", outputs.stdout, outputs.submit),
            outputs.stdout.clone(),
            outputs.submit.clone(),
        ];
        let output_segments: Vec<Segment> = self
            .find_output_choice()
            .map(|_| {
                output_labels
                    .into_iter()
                    .enumerate()
                    .map(|(index, label)| Segment {
                        label: label.into(),
                        selected: index == self.selected_output,
                        on_click: Box::new(
                            cx.listener(move |view, _, _, cx| view.choose_output(index, cx)),
                        ),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(
            window_chrome::apply_radii(div(), radii)
                .id("submit-modal")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000066))
                .on_click(cx.listener(|view, _, _, cx| view.close_submit_modal(cx)))
                .child(
                    div()
                        .id("submit-modal-card")
                        .occlude()
                        .w(scaled_px(420.))
                        .max_w_full()
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .rounded(px(theme::CARD_RADIUS))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.card))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(self.get_submit_label()),
                        )
                        .child(
                            div()
                                .px_2p5()
                                .py_2()
                                .rounded_lg()
                                .bg(rgb(palette.surface))
                                .child(self.render_comment_input(
                                    modal,
                                    |view, _, cx| view.submit(cx),
                                    |view, _, cx| view.close_submit_modal(cx),
                                    cx,
                                )),
                        )
                        .when(!segments.is_empty(), |card| {
                            card.child(render_segmented("event", segments, palette))
                        })
                        .when(!output_segments.is_empty(), |card| {
                            card.child(render_segmented("output", output_segments, palette))
                        })
                        .children(self.error.clone().map(|text| {
                            div()
                                .text_size(scaled_px(12.))
                                .text_color(rgb(palette.removed_text))
                                .child(text)
                        }))
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap_2()
                                .child(render_small_button(
                                    "submit-modal-cancel",
                                    "Cancel",
                                    palette,
                                    cx.listener(|view, _, _, cx| view.close_submit_modal(cx)),
                                ))
                                .child(
                                    render_button(
                                        "submit-modal-submit",
                                        ButtonSize::Small,
                                        !self.sending,
                                        palette,
                                    )
                                    .when(!self.sending, |button| {
                                        button
                                            .on_click(cx.listener(|view, _, _, cx| view.submit(cx)))
                                    })
                                    .when(self.sending, |button| {
                                        button.child(render_spinner(
                                            "submit-modal-spinner",
                                            SpinnerSize::Small,
                                        ))
                                    })
                                    .child(if self.sending { "Sending…" } else { "Submit" }),
                                ),
                        ),
                ),
        )
    }
}

pub fn describe_event(event: &str) -> &str {
    match event {
        "COMMENT" => "Comment",
        "APPROVE" => "Approve",
        "REQUEST_CHANGES" => "Request changes",
        other => other,
    }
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
            raw: Some("\tlet x = 1;".into()),
            changes: Vec::new(),
        };
        let removed = DiffLine {
            kind: LineKind::Removed,
            old: Some(40),
            new: None,
            text: "fn legacy() {}".into(),
            raw: None,
            changes: Vec::new(),
        };
        let range = [
            DiffLine {
                kind: LineKind::Removed,
                old: Some(7),
                new: None,
                text: "old();".into(),
                raw: None,
                changes: Vec::new(),
            },
            DiffLine {
                kind: LineKind::Added,
                old: None,
                new: Some(7),
                text: "new();".into(),
                raw: None,
                changes: Vec::new(),
            },
            DiffLine {
                kind: LineKind::Context,
                old: Some(8),
                new: Some(8),
                text: "end();".into(),
                raw: None,
                changes: Vec::new(),
            },
        ];
        let submission = build_submission(
            false,
            Some("REQUEST_CHANGES"),
            Some("Looks good overall"),
            [
                SentComment {
                    diff: None,
                    path: "src/a.rs",
                    lines: &[added],
                    body: "use a\nconst",
                },
                SentComment {
                    diff: None,
                    path: "src/b.rs",
                    lines: &[removed],
                    body: "Keep it",
                },
                SentComment {
                    diff: Some("PR"),
                    path: "src/c.rs",
                    lines: &range,
                    body: "Merge these",
                },
            ],
            [SentReply {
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
                    { "path": "src/a.rs", "line": 12, "side": "RIGHT", "quote": "\tlet x = 1;", "body": "use a\nconst" },
                    { "path": "src/b.rs", "line": 40, "side": "LEFT", "quote": "fn legacy() {}", "body": "Keep it" },
                    { "diff": "PR", "path": "src/c.rs", "start_line": 7, "start_side": "LEFT", "line": 8, "side": "RIGHT", "quote": "old();\nnew();\nend();", "body": "Merge these" },
                ],
                "replies": [
                    { "thread": "PRRT_xxx", "body": "Fixed in abc123" },
                ],
                "resolve": ["PRRT_yyy"],
            })
        );
    }
}
