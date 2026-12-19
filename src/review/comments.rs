use gpui::{Entity, Focusable, Window, prelude::*};
use gpui_component::input::TextareaState;

use crate::badge::{Badge, Tag, build_badge_markdown, parse_badge};
use crate::diff::{DiffLine, FileDiff, LineKind, LineRef, get_raw_text};
use crate::review::{ReviewView, Row, create_comment_input, slice_lines};

pub(super) const SUGGESTION_FENCE: &str = "```suggestion";

#[derive(Clone, PartialEq)]
pub struct Comment {
    pub start: LineRef,
    pub body: String,
}

pub struct CommentEditor {
    pub start: LineRef,
    pub anchor: LineRef,
    pub input: Entity<TextareaState>,
    pub badge: Option<Badge>,
}

impl ReviewView {
    pub(super) fn open_comment_editor(
        &mut self,
        anchor: LineRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.anchor == anchor)
        {
            return;
        }
        let existing = self.comments.get(&anchor).cloned().unwrap_or(Comment {
            start: anchor,
            body: String::new(),
        });
        self.show_comment_editor(existing.start, anchor, &existing.body, window, cx);
    }

    pub fn show_comment_editor(
        &mut self,
        start: LineRef,
        anchor: LineRef,
        existing: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (badge, text) =
            parse_badge(existing).map_or((None, existing), |(badge, rest)| (Some(badge), rest));
        let input = create_comment_input("Leave a comment", text, window, cx);
        window.focus(&input.read(cx).focus_handle(cx), cx);
        self.editor = Some(CommentEditor {
            start,
            anchor,
            input,
            badge,
        });
        self.sync_rows();
        self.pending_reveal = self.rows.iter().position(|row| *row == Row::Editor);
        self.save_drafts(cx);
        cx.notify();
    }

    pub(super) fn delete_comment(&mut self, anchor: LineRef, cx: &mut Context<Self>) {
        self.comments.remove(&anchor);
        self.sync_rows();
        self.save_drafts(cx);
        cx.notify();
    }

    pub(super) fn toggle_badge_label(&mut self, label: Tag, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.badge = match editor.badge {
                Some(badge) if badge.label.name == label.name => None,
                badge => Some(Badge {
                    label,
                    decoration: badge.and_then(|badge| badge.decoration),
                }),
            };
            self.save_drafts(cx);
            cx.notify();
        }
    }

    pub(super) fn toggle_badge_decoration(&mut self, decoration: Tag, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.badge = editor.badge.map(|badge| Badge {
                decoration: (badge.decoration.map(|tag| tag.name) != Some(decoration.name))
                    .then_some(decoration),
                ..badge
            });
            self.save_drafts(cx);
            cx.notify();
        }
    }

    pub(super) fn can_suggest(&self) -> bool {
        self.editor.as_ref().is_some_and(|editor| {
            is_suggestable(slice_lines(&self.review.files, editor.start, editor.anchor))
        })
    }

    pub(super) fn get_suggestion(&self) -> Option<String> {
        let editor = self.editor.as_ref()?;
        get_original_text(&self.review.files, editor.start, editor.anchor)
    }

    pub(super) fn get_draft_original(&self, anchor: LineRef) -> Option<String> {
        let comment = self.comments.get(&anchor)?;
        comment
            .body
            .contains(SUGGESTION_FENCE)
            .then(|| get_original_text(&self.review.files, comment.start, anchor))
            .flatten()
    }

    pub(super) fn insert_suggestion(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((input, lines)) = self
            .get_suggestion()
            .and_then(|lines| Some((self.editor.as_ref()?.input.clone(), lines)))
        else {
            return;
        };
        input.update(cx, |input, cx| {
            let prefix = if input.cursor_position().character > 0 {
                "\n"
            } else {
                ""
            };
            input.insert(format!("{prefix}{SUGGESTION_FENCE}\n{lines}"), window, cx);
            let end = input.cursor_position();
            input.insert("\n```", window, cx);
            input.set_cursor_position(end, window, cx);
        });
    }

    pub(super) fn close_editor(&mut self, cx: &mut Context<Self>) {
        self.editor = None;
        self.sync_rows();
        self.save_drafts(cx);
        cx.notify();
    }

    pub(super) fn save_editor(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_ref() {
            let value = editor.input.read(cx).value();
            let text = value.trim();
            if text.is_empty() {
                self.comments.remove(&editor.anchor);
            } else {
                let badge = editor.badge.map(build_badge_markdown).unwrap_or_default();
                self.comments.insert(
                    editor.anchor,
                    Comment {
                        start: editor.start,
                        body: format!("{badge}{text}"),
                    },
                );
            }
        }
        self.close_editor(cx);
    }
}

pub(super) fn get_original_text(
    files: &[FileDiff],
    start: LineRef,
    anchor: LineRef,
) -> Option<String> {
    let lines = slice_lines(files, start, anchor);
    is_suggestable(lines).then(|| {
        lines
            .iter()
            .map(get_raw_text)
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn is_suggestable(lines: &[DiffLine]) -> bool {
    lines.iter().all(|line| line.kind != LineKind::Removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::parse_diff;

    #[test]
    fn keeps_tabs_in_suggested_lines() {
        let files = parse_diff(
            "diff --git a/a.go b/a.go\n--- a/a.go\n+++ b/a.go\n@@ -1,1 +1,2 @@\n x\n+\ty := 1\n",
        );
        let at = |line| LineRef {
            file: 0,
            hunk: 0,
            line,
        };
        assert_eq!(
            get_original_text(&files, at(0), at(1)).as_deref(),
            Some("x\n\ty := 1")
        );
    }
}
