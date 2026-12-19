use cpui::{Id, Key, Response, Shortcut, Ui};

use crate::badge::{Badge, Tag, build_badge_markdown, parse_badge};
use crate::diff::{DiffLine, FileDiff, LineKind, LineRef, get_raw_text};
use crate::review::review_keys::ReviewCommand;
use crate::review::{COMMENT_MAX_ROWS, FocusTarget, ReviewView, Row, slice_lines};

pub(super) const SUGGESTION_FENCE: &str = "```suggestion";

#[derive(Clone, PartialEq)]
pub struct Comment {
    pub start: LineRef,
    pub body: String,
}

pub struct CommentEditor {
    pub start: LineRef,
    pub anchor: LineRef,
    pub text: String,
    pub badge: Option<Badge>,
}

#[derive(Default)]
pub(super) struct NotesUi {
    focused_input: Option<Id>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CommentInputEvent {
    Idle,
    Changed,
    Saved,
    Cancelled,
}

pub(super) struct NoteInput {
    pub event: CommentInputEvent,
    pub response: Response,
    pub suggested: bool,
}

impl ReviewView {
    pub(super) fn open_comment_editor(&mut self, anchor: LineRef) {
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
        self.show_comment_editor(existing.start, anchor, &existing.body);
    }

    pub fn show_comment_editor(&mut self, start: LineRef, anchor: LineRef, existing: &str) {
        let (badge, text) =
            parse_badge(existing).map_or((None, existing), |(badge, rest)| (Some(badge), rest));
        self.editor = Some(CommentEditor {
            start,
            anchor,
            text: text.to_string(),
            badge,
        });
        self.focus_request = Some(FocusTarget::CommentEditor);
        self.sync_rows();
        self.pending_reveal = self.rows.iter().position(|row| *row == Row::Editor);
        self.save_drafts();
    }

    pub(super) fn delete_comment(&mut self, anchor: LineRef) {
        self.comments.remove(&anchor);
        self.sync_rows();
        self.save_drafts();
    }

    pub(super) fn toggle_badge_label(&mut self, label: Tag) {
        if let Some(editor) = self.editor.as_mut() {
            editor.badge = match editor.badge {
                Some(badge) if badge.label.name == label.name => None,
                badge => Some(Badge {
                    label,
                    decoration: badge.and_then(|badge| badge.decoration),
                }),
            };
            self.save_drafts();
        }
    }

    pub(super) fn toggle_badge_decoration(&mut self, decoration: Tag) {
        if let Some(editor) = self.editor.as_mut() {
            editor.badge = editor.badge.map(|badge| Badge {
                decoration: (badge.decoration.map(|tag| tag.name) != Some(decoration.name))
                    .then_some(decoration),
                ..badge
            });
            self.save_drafts();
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

    pub(super) fn build_suggestion(
        &self,
        caret_at_line_start: bool,
    ) -> Option<(String, &'static str)> {
        let lines = self.get_suggestion()?;
        let prefix = if caret_at_line_start { "" } else { "\n" };
        Some((format!("{prefix}{SUGGESTION_FENCE}\n{lines}"), "\n```"))
    }

    pub(super) fn close_editor(&mut self) {
        self.editor = None;
        self.notes_ui.focused_input = None;
        self.comment_focused = false;
        self.sync_rows();
        self.save_drafts();
    }

    pub(super) fn track_note_focus(&mut self, input: &Response) {
        let id = input.id();
        self.notes_ui.focused_input = match self.notes_ui.focused_input {
            _ if input.focused() => Some(id),
            Some(focused) if focused == id => None,
            focused => focused,
        };
        self.comment_focused = self.notes_ui.focused_input.is_some();
    }

    pub(super) fn save_editor(&mut self) {
        if let Some(editor) = self.editor.as_ref() {
            let text = editor.text.trim();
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
        self.close_editor();
    }
}

pub(super) fn show_comment_input(
    ui: &mut Ui<'_>,
    text: &mut String,
    placeholder: &str,
    focus: bool,
) -> CommentInputEvent {
    show_note_input(ui, text, placeholder, focus, false).event
}

pub(super) fn show_note_input(
    ui: &mut Ui<'_>,
    text: &mut String,
    placeholder: &str,
    focus: bool,
    editor: bool,
) -> NoteInput {
    ui.column().w_fill().children(|ui| {
        let was_focused = ui.local("focused", || false);
        let saved = was_focused && ui.input().command && ui.take_key(Key::Enter);
        let cancelled = was_focused && ui.take_key(Key::Escape);
        let suggested = was_focused && editor && ui.shortcut_pressed(Shortcut::command('g'));
        if editor {
            ui.set_action_enabled(ReviewCommand::SelectNextMatch, !was_focused);
        }
        let response = ui
            .text_input(text)
            .placeholder(placeholder)
            .multiline(1)
            .max_rows(COMMENT_MAX_ROWS)
            .response();
        if focus {
            ui.focus(&response);
        }
        ui.local_mut("focused", || false, |focused| *focused = response.focused());
        let event = if saved {
            CommentInputEvent::Saved
        } else if cancelled {
            CommentInputEvent::Cancelled
        } else if response.changed() {
            CommentInputEvent::Changed
        } else {
            CommentInputEvent::Idle
        };
        NoteInput {
            event,
            response,
            suggested,
        }
    })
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
