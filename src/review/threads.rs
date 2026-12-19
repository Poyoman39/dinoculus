use cpui::Ui;

use crate::badge::show_comment_body;
use crate::button::show_small_button;
use crate::diff::{FileDiff, LineRef, Side, find_file_index, find_line};
use crate::load::Thread;
use crate::review::comments::{
    CommentInputEvent, SUGGESTION_FENCE, get_original_text, show_note_input,
};
use crate::review::inline_notes::show_barred_box;
use crate::review::{FocusTarget, ReplyBox, ReviewView};
use crate::theme;

pub struct PlacedThread {
    pub thread: Thread,
    pub(super) file: Option<usize>,
    pub(super) anchor: Option<LineRef>,
    original: Option<String>,
}

impl PlacedThread {
    pub(super) fn get_original(&self, body: &str) -> Option<String> {
        body.contains(SUGGESTION_FENCE)
            .then(|| self.original.clone())
            .flatten()
    }
}

impl ReplyBox {
    pub(super) fn get_text(&self, inline: bool) -> &str {
        if inline { &self.inline } else { &self.panel }
    }

    pub(super) fn get_text_mut(&mut self, inline: bool) -> &mut String {
        if inline {
            &mut self.inline
        } else {
            &mut self.panel
        }
    }
}

impl ReviewView {
    pub(super) fn get_reply_text_mut(
        &mut self,
        thread: usize,
        inline: bool,
    ) -> Option<&mut String> {
        let id = self.threads.get(thread)?.thread.id.clone();
        Some(self.reply_boxes.entry(id).or_default().get_text_mut(inline))
    }

    pub(super) fn edit_reply(&mut self, thread: usize, inline: bool) {
        let Some(placed) = self.threads.get(thread) else {
            return;
        };
        let id = placed.thread.id.clone();
        let body = self.replies.remove(&id).unwrap_or_default();
        *self
            .reply_boxes
            .entry(id.clone())
            .or_default()
            .get_text_mut(inline) = body;
        self.focus_request = Some(FocusTarget::Reply { thread: id, inline });
        self.save_drafts();
    }

    pub(super) fn delete_reply(&mut self, thread: usize) {
        let Some(placed) = self.threads.get(thread) else {
            return;
        };
        self.replies.remove(&placed.thread.id);
        self.save_drafts();
    }

    pub(super) fn toggle_resolve(&mut self, thread_id: &str) {
        if !self.resolves.remove(thread_id) {
            self.resolves.insert(thread_id.to_string());
        }
        self.save_drafts();
    }

    pub(super) fn save_reply(&mut self, thread: usize, inline: bool) {
        let Some(placed) = self.threads.get(thread) else {
            return;
        };
        let id = placed.thread.id.clone();
        let reply = self.reply_boxes.entry(id.clone()).or_default();
        let body = reply.get_text(inline).trim().to_string();
        if body.is_empty() {
            return;
        }
        reply.get_text_mut(inline).clear();
        self.replies.insert(id, body);
        self.save_drafts();
    }

    pub(super) fn cancel_reply(&mut self, thread: usize, inline: bool) {
        if let Some(text) = self.get_reply_text_mut(thread, inline) {
            text.clear();
        }
        self.save_drafts();
    }
}

enum ReplyAction {
    Submit,
    Edit,
    Delete,
    Resolve,
}

pub(super) fn show_reply_box(view: &mut ReviewView, ui: &mut Ui<'_>, thread: usize, inline: bool) {
    let Some(placed) = view.threads.get(thread) else {
        return;
    };
    let resolve_label = get_resolve_label(view, placed);
    let action = match view.replies.get(&placed.thread.id) {
        Some(body) => show_draft_reply(view, ui, placed, body, resolve_label),
        None => {
            let focus = matches!(
                &view.focus_request,
                Some(FocusTarget::Reply { thread: requested, inline: requested_inline })
                    if *requested == placed.thread.id && *requested_inline == inline
            );
            let Some(text) = view.get_reply_text_mut(thread, inline) else {
                return;
            };
            let filled = !text.trim().is_empty();
            let (note, action) = ui.row().w_fill().items_start().gap(4).children(|ui| {
                let note = show_note_input(ui, text, "Reply", focus, false);
                let submitted = filled && show_small_button(ui, "Submit").clicked();
                let resolved =
                    resolve_label.is_some_and(|label| show_small_button(ui, label).clicked());
                let action = if submitted {
                    Some(ReplyAction::Submit)
                } else if resolved {
                    Some(ReplyAction::Resolve)
                } else {
                    None
                };
                (note, action)
            });
            if focus {
                view.focus_request = None;
            }
            if inline {
                view.track_note_focus(&note.response);
            }
            match note.event {
                CommentInputEvent::Changed => view.save_drafts(),
                CommentInputEvent::Saved => view.save_reply(thread, inline),
                CommentInputEvent::Cancelled => view.cancel_reply(thread, inline),
                CommentInputEvent::Idle => {}
            }
            action
        }
    };
    match action {
        Some(ReplyAction::Submit) => view.save_reply(thread, inline),
        Some(ReplyAction::Edit) => view.edit_reply(thread, inline),
        Some(ReplyAction::Delete) => view.delete_reply(thread),
        Some(ReplyAction::Resolve) => {
            let id = view.threads[thread].thread.id.clone();
            view.toggle_resolve(&id);
        }
        None => {}
    }
}

fn get_resolve_label(view: &ReviewView, placed: &PlacedThread) -> Option<&'static str> {
    (!placed.thread.resolved).then(|| {
        if view.resolves.contains(&placed.thread.id) {
            "Unresolve"
        } else {
            "Resolve"
        }
    })
}

fn show_draft_reply(
    view: &ReviewView,
    ui: &mut Ui<'_>,
    placed: &PlacedThread,
    body: &str,
    resolve_label: Option<&'static str>,
) -> Option<ReplyAction> {
    let palette = theme::get_palette(ui);
    let accent = view.review.mode.get_mode_colors(palette).accent;
    let author = view.review.viewer.as_deref().unwrap_or("You");
    let original = placed.get_original(body);
    show_barred_box(ui, palette.inset, accent, |ui| {
        ui.column().w_fill().gap(4).px(8).py(6).children(|ui| {
            ui.row().gap(8).text_size(11).children(|ui| {
                ui.text(author).font_semibold();
                ui.text("Draft").text_color(theme::rgb(palette.text_faint));
            });
            show_comment_body(ui, body, original.as_deref());
            ui.row().gap(4).children(|ui| {
                let edited = show_small_button(ui, "Edit").clicked();
                let deleted = show_small_button(ui, "Delete").clicked();
                let resolved =
                    resolve_label.is_some_and(|label| show_small_button(ui, label).clicked());
                if edited {
                    Some(ReplyAction::Edit)
                } else if deleted {
                    Some(ReplyAction::Delete)
                } else if resolved {
                    Some(ReplyAction::Resolve)
                } else {
                    None
                }
            })
        })
    })
}

pub(super) fn place_threads(files: &[FileDiff], threads: Vec<Thread>) -> Vec<PlacedThread> {
    let mut placed: Vec<PlacedThread> = threads
        .into_iter()
        .map(|thread| {
            let file = find_file_index(files, &thread.path);
            let anchor = file
                .zip(thread.line)
                .and_then(|(file, line)| find_line(files, file, thread.side, line));
            let original = find_original(files, &thread, anchor);
            PlacedThread {
                thread,
                file,
                anchor,
                original,
            }
        })
        .collect();
    placed.sort_by(|a, b| get_thread_order(a).cmp(&get_thread_order(b)));
    placed
}

fn find_original(files: &[FileDiff], thread: &Thread, anchor: Option<LineRef>) -> Option<String> {
    let anchor = anchor.filter(|_| thread.side == Side::Right)?;
    let start = thread.start_line.map_or(Some(anchor), |line| {
        find_line(files, anchor.file, Side::Right, line)
    })?;
    (start.hunk == anchor.hunk && start.line <= anchor.line)
        .then(|| get_original_text(files, start, anchor))
        .flatten()
}

fn get_thread_order(placed: &PlacedThread) -> (usize, &str, Option<LineRef>) {
    (
        placed.file.unwrap_or(usize::MAX),
        &placed.thread.path,
        placed.anchor,
    )
}
