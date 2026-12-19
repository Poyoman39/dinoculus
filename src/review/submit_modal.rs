use cpui::{Key, Shortcut, Ui};

use crate::button::{self, ButtonSize};
use crate::review::comments::{CommentInputEvent, show_comment_input};
use crate::review::{FocusTarget, ReviewView};
use crate::spinner::{SpinnerSize, show_spinner};
use crate::submit::describe_event;
use crate::theme;

const SUBMIT_DIALOG: &str = "submit";
const ERROR_FONT_SIZE: f32 = 12.;

enum SubmitEvent {
    Idle,
    Changed,
    PickEvent(usize),
    PickOutput(usize),
    Submit,
    Cancel,
}

pub(super) fn show(view: &mut ReviewView, ui: &mut Ui<'_>) {
    sync_dialog(ui, SUBMIT_DIALOG, view.submit_modal.is_some());
    let focus = view.focus_request == Some(FocusTarget::Submit);
    let title = view.get_submit_label();
    let outputs = &view.review.mode.outputs;
    let output_labels = view.find_output_choice().map(|_| {
        [
            format!("{} + {}", outputs.stdout, outputs.submit),
            outputs.stdout.clone(),
            outputs.submit.clone(),
        ]
    });
    let event = ui
        .dialog(SUBMIT_DIALOG)
        .title(title)
        .children(|ui| show_submit_body(view, ui, output_labels.as_ref(), focus));
    if event.is_some() && focus {
        view.focus_request = None;
    }
    match event.unwrap_or(SubmitEvent::Idle) {
        SubmitEvent::Idle => {}
        SubmitEvent::Changed => view.save_drafts(),
        SubmitEvent::PickEvent(index) => view.choose_event(index),
        SubmitEvent::PickOutput(index) => view.choose_output(index),
        SubmitEvent::Submit => view.submit(),
        SubmitEvent::Cancel => view.close_submit_modal(),
    }
    if ui.dialog_dismissed(SUBMIT_DIALOG) {
        view.close_submit_modal();
    }
}

fn show_submit_body(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    output_labels: Option<&[String; 3]>,
    focus: bool,
) -> SubmitEvent {
    let palette = theme::get_palette(ui);
    let mod_enter_pressed = take_mod_enter(ui);
    let input_event = ui
        .column()
        .w_fill()
        .px(10)
        .py(8)
        .rounded_lg()
        .bg(theme::rgb(palette.surface))
        .children(|ui| {
            view.submit_modal
                .as_mut()
                .map_or(CommentInputEvent::Idle, |message| {
                    show_comment_input(ui, message, "Leave a comment (optional)", focus)
                })
        });
    let events: Vec<&str> = view
        .review
        .mode
        .events
        .iter()
        .map(|event| describe_event(event))
        .collect();
    let picked_event = (!events.is_empty())
        .then(|| button::show_segmented(ui, &events, view.selected_event))
        .flatten();
    let picked_output = output_labels.and_then(|labels| {
        button::show_segmented(
            ui,
            &labels.each_ref().map(String::as_str),
            view.selected_output,
        )
    });
    if let Some(error) = view.error.as_deref() {
        ui.text(error)
            .text_size(ERROR_FONT_SIZE)
            .text_color(theme::rgb(palette.removed_text));
    }
    let sending = view.sending;
    let (cancelled, submitted) = ui.row().w_fill().justify_end().gap(8).children(|ui| {
        let cancelled = button::show_small_button(ui, "Cancel").clicked();
        let submitted = button::show_button(ui, ButtonSize::Small, !sending, |ui| {
            if sending {
                show_spinner(ui, SpinnerSize::Small);
            }
            ui.text(if sending { "Sending…" } else { "Submit" });
        })
        .clicked();
        (cancelled, submitted)
    });
    if mod_enter_pressed || submitted || matches!(input_event, CommentInputEvent::Saved) {
        SubmitEvent::Submit
    } else if cancelled || matches!(input_event, CommentInputEvent::Cancelled) {
        SubmitEvent::Cancel
    } else if let Some(index) = picked_event {
        SubmitEvent::PickEvent(index)
    } else if let Some(index) = picked_output {
        SubmitEvent::PickOutput(index)
    } else if matches!(input_event, CommentInputEvent::Changed) {
        SubmitEvent::Changed
    } else {
        SubmitEvent::Idle
    }
}

pub(super) fn sync_dialog(ui: &mut Ui<'_>, key: &str, open: bool) {
    match (open, ui.is_dialog_open(key)) {
        (true, false) => ui.open_dialog(key),
        (false, true) => ui.close_dialog(key),
        _ => {}
    }
}

pub(super) fn take_mod_enter(ui: &mut Ui<'_>) -> bool {
    ui.input()
        .shortcuts
        .contains(&Shortcut::command(Key::Enter))
        && ui.take_key(Key::Enter)
}
