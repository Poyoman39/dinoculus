use cpui::Ui;

use crate::diff::LineRef;
use crate::review::comments::{CommentInputEvent, show_comment_input};
use crate::review::threads::show_reply_box;
use crate::review::{FocusTarget, ReviewView};

const NOTE_WIDTH: f32 = 720.;

pub(super) fn show_inline_comment(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    row: usize,
    anchor: LineRef,
) {
    if let Some(comment) = view.comments.get(&anchor) {
        ui.text(format_args!("{row}: {}", comment.body));
    }
}

pub(super) fn show_inline_thread(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    row: usize,
    thread: usize,
) {
    ui.text(format_args!("{row}: {}", view.threads[thread].thread.path));
    show_reply_box(view, ui, thread, true);
}

pub(super) fn show_resolved_thread(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    row: usize,
    thread: usize,
) {
    ui.text(format_args!("{row}: {}", view.threads[thread].thread.path));
}

pub(super) fn show_editor(view: &mut ReviewView, ui: &mut Ui<'_>) {
    let focus = view.focus_request == Some(FocusTarget::CommentEditor);
    let Some(editor) = view.editor.as_mut() else {
        return;
    };
    let event = show_comment_input(ui, &mut editor.text, "Leave a comment", focus);
    if focus {
        view.focus_request = None;
    }
    if event == CommentInputEvent::Changed {
        view.save_drafts();
    }
}
