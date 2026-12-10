use gpui::{Entity, Focusable, Window, prelude::*};
use gpui_component::input::InputState;

use crate::badge::{Badge, Tag, build_badge_markdown, parse_badge};
use crate::diff::LineRef;
use crate::review::{ReviewView, Row, create_comment_input};

#[derive(Clone, PartialEq)]
pub struct Comment {
    pub start: LineRef,
    pub body: String,
}

pub struct CommentEditor {
    pub start: LineRef,
    pub anchor: LineRef,
    pub input: Entity<InputState>,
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
        window.focus(&input.read(cx).focus_handle(cx));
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
