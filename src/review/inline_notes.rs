use std::time::Instant;

use cpui::{CursorIcon, Easing, Response, Ui};

use crate::badge::{Badge, DECORATIONS, LABELS, Tag, show_badge_chip, show_comment_body};
use crate::button::{
    ButtonColors, ButtonSize, get_button_colors, show_colored_button, show_divider,
};
use crate::diff::LineRef;
use crate::review::comments::{CommentInputEvent, show_note_input};
use crate::review::panel::{PanelItem, show_comment_actions};
use crate::review::thread_markers::format_count;
use crate::review::threads::show_reply_box;
use crate::review::{FocusTarget, PULSE_DURATION, ReviewView};
use crate::theme::{self, Palette};

const NOTE_WIDTH: f32 = 720.;

#[derive(Clone, Copy)]
enum EditorAction {
    Label(Tag),
    Decoration(Tag),
    Suggest,
    Close,
}

pub(super) fn show_inline_comment(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    _row: usize,
    anchor: LineRef,
) {
    let palette = theme::get_palette(ui);
    let accent = view.review.mode.get_mode_colors(palette).accent;
    let pulse = get_pulse(view, ui, Some(anchor));
    let original = view.get_draft_original(anchor);
    let gutter = view.get_gutter_width();
    let (_, card) = show_note_row(ui, gutter, |ui| {
        show_note_card(ui, accent, pulse, |ui, hovered| {
            ui.row()
                .w_fill()
                .items_start()
                .gap(8)
                .px(10)
                .py(6)
                .children(|ui| {
                    let body = view
                        .comments
                        .get(&anchor)
                        .map(|comment| comment.body.as_str())
                        .unwrap_or_default();
                    ui.column()
                        .w_fill()
                        .text_size(12.5)
                        .text_color(theme::rgb(palette.text))
                        .children(|ui| show_comment_body(ui, body, original.as_deref()));
                    ui.row()
                        .opacity(if hovered { 1. } else { 0. })
                        .disabled(!hovered)
                        .children(|ui| show_comment_actions(view, ui, anchor));
                });
        })
    });
    if card.clicked() {
        view.open_comment_editor(anchor);
    }
}

pub(super) fn show_inline_thread(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    _row: usize,
    thread: usize,
) {
    let palette = theme::get_palette(ui);
    let pulse = get_pulse(view, ui, view.threads[thread].anchor);
    let gutter = view.get_gutter_width();
    let (_, card) = show_note_row(ui, gutter, |ui| {
        show_note_card(ui, palette.github_mark, pulse, |ui, _| {
            ui.column().w_fill().gap(4).px(10).py(6).children(|ui| {
                show_thread_messages(view, ui, thread);
                show_thread_reply(view, ui, thread);
            });
        })
    });
    if card.clicked() {
        view.reveal_card(PanelItem::Thread(thread));
    }
}

pub(super) fn show_resolved_thread(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    _row: usize,
    thread: usize,
) {
    let palette = theme::get_palette(ui);
    let pulse = get_pulse(view, ui, view.threads[thread].anchor);
    let gutter = view.get_gutter_width();
    let expanded = view.is_thread_expanded(thread);
    let (summary_clicked, card) = show_note_row(ui, gutter, |ui| {
        show_note_card(ui, palette.github_mark, pulse, |ui, _| {
            ui.column().w_fill().gap(4).px(10).py(6).children(|ui| {
                let summary = show_resolved_summary(view, ui, thread, expanded, palette);
                if expanded {
                    show_thread_messages(view, ui, thread);
                    show_thread_reply(view, ui, thread);
                }
                summary.clicked()
            })
        })
    });
    if summary_clicked || (card.clicked() && !expanded) {
        view.toggle_thread(thread);
    } else if card.clicked() {
        view.reveal_card(PanelItem::Thread(thread));
    }
}

fn show_resolved_summary(
    view: &ReviewView,
    ui: &mut Ui<'_>,
    thread: usize,
    expanded: bool,
    palette: &Palette,
) -> Response {
    let comments = &view.threads[thread].thread.comments;
    let author = comments
        .first()
        .map(|comment| comment.author.as_str())
        .unwrap_or_default();
    let replies = comments.len().saturating_sub(1);
    let (_, summary) = ui
        .row()
        .gap(6)
        .text_size(11.5)
        .text_color(theme::rgb(palette.text_muted))
        .opacity(theme::RESOLVED_OPACITY)
        .children_with_response(|ui| {
            ui.text("✓").text_color(theme::rgb(palette.github_mark));
            ui.text(format_args!("1 resolved comment · {author}"));
            if replies > 0 {
                ui.text(format_args!(
                    "· {}",
                    format_count(replies, "reply", "replies")
                ));
            }
            ui.text(if expanded { "▾" } else { "▸" })
                .text_color(theme::rgb(palette.text_faint));
        });
    summary
}

fn show_thread_messages(view: &ReviewView, ui: &mut Ui<'_>, thread: usize) {
    let palette = theme::get_palette(ui);
    let placed = &view.threads[thread];
    let resolved = placed.thread.resolved || view.resolves.contains(&placed.thread.id);
    ui.column()
        .w_fill()
        .gap(4)
        .when(resolved, |messages| {
            messages.opacity(theme::RESOLVED_OPACITY)
        })
        .children(|ui| {
            for comment in &placed.thread.comments {
                ui.row()
                    .w_fill()
                    .items_start()
                    .gap(8)
                    .text_size(12)
                    .children(|ui| {
                        ui.text(&comment.author).font_semibold();
                        let original = placed.get_original(&comment.body);
                        ui.column()
                            .w_fill()
                            .text_color(theme::rgb(palette.text_muted))
                            .children(|ui| {
                                show_comment_body(ui, &comment.body, original.as_deref())
                            });
                    });
            }
        });
}

fn show_thread_reply(view: &mut ReviewView, ui: &mut Ui<'_>, thread: usize) {
    ui.column()
        .w_fill()
        .children_with_response(|ui| show_reply_box(view, ui, thread, true));
}

pub(super) fn show_editor(view: &mut ReviewView, ui: &mut Ui<'_>) {
    let suggestable = view.can_suggest();
    let focus = view.focus_request == Some(FocusTarget::CommentEditor);
    let gutter = view.get_gutter_width();
    let Some(editor) = view.editor.as_mut() else {
        return;
    };
    let badge = editor.badge;
    let palette = theme::get_palette(ui);
    let (action, note) = show_note_row(ui, gutter, |ui| {
        ui.column()
            .w_fill()
            .max_w(NOTE_WIDTH)
            .p(8)
            .gap(6)
            .rounded(8)
            .bg(theme::rgb(palette.surface))
            .border(1, theme::rgb(palette.border_muted))
            .children(|ui| {
                let action = show_editor_toolbar(ui, badge, suggestable, palette);
                let note = show_note_input(ui, &mut editor.text, "Leave a comment", focus, true);
                ui.text(if suggestable {
                    "⌘Enter to save · ⌘G to suggest · Esc to cancel"
                } else {
                    "⌘Enter to save · Esc to cancel"
                })
                .text_size(11)
                .text_color(theme::rgb(palette.text_faint));
                (action, note)
            })
    });
    if focus {
        view.focus_request = None;
    }
    view.track_note_focus(&note.response);
    match note.event {
        CommentInputEvent::Changed => view.save_drafts(),
        CommentInputEvent::Saved => view.save_editor(),
        CommentInputEvent::Cancelled => view.close_editor(),
        CommentInputEvent::Idle => {}
    }
    if note.suggested {
        insert_suggestion(view, ui, &note.response);
    }
    match action {
        Some(EditorAction::Label(label)) => {
            view.toggle_badge_label(label);
            ui.focus(&note.response);
        }
        Some(EditorAction::Decoration(decoration)) => {
            view.toggle_badge_decoration(decoration);
            ui.focus(&note.response);
        }
        Some(EditorAction::Suggest) => insert_suggestion(view, ui, &note.response),
        Some(EditorAction::Close) => view.close_editor(),
        None => {}
    }
}

fn show_editor_toolbar(
    ui: &mut Ui<'_>,
    badge: Option<Badge>,
    suggestable: bool,
    palette: &Palette,
) -> Option<EditorAction> {
    let selected_label = badge.map(|badge| badge.label.name);
    let selected_decoration = badge
        .and_then(|badge| badge.decoration)
        .map(|decoration| decoration.name);
    let ghost = ButtonColors {
        background: theme::rgba(theme::TRANSPARENT),
        ..get_button_colors(palette)
    };
    ui.row().w_fill().items_start().gap(8).children(|ui| {
        let tag = ui.flow().w_fill().gap(4).children(|ui| {
            let label = LABELS.into_iter().fold(None, |picked, label| {
                let selected = selected_label == Some(label.name);
                let clicked = show_badge_chip(ui, label, selected, true).clicked();
                picked.or(clicked.then_some(EditorAction::Label(label)))
            });
            ui.row().px(4).children(show_divider);
            let decoration = DECORATIONS.into_iter().fold(None, |picked, decoration| {
                let selected = selected_decoration == Some(decoration.name);
                let clicked = show_badge_chip(ui, decoration, selected, badge.is_some()).clicked();
                picked.or(clicked.then_some(EditorAction::Decoration(decoration)))
            });
            label.or(decoration)
        });
        let suggest = suggestable
            && show_colored_button(ui, ButtonSize::Small, true, ghost, |ui| {
                ui.text("Suggest change");
            })
            .clicked();
        let close = show_colored_button(ui, ButtonSize::Small, true, ghost, |ui| {
            ui.text("×");
        })
        .clicked();
        tag.or(suggest.then_some(EditorAction::Suggest))
            .or(close.then_some(EditorAction::Close))
    })
}

fn insert_suggestion(view: &ReviewView, ui: &mut Ui<'_>, input: &Response) {
    let Some(editor) = view.editor.as_ref() else {
        return;
    };
    let end = editor.text.len();
    let range = ui
        .text_selection(input)
        .map_or(end..end, |selection| selection.range());
    let caret_at_line_start = range.start == 0 || editor.text[..range.start].ends_with('\n');
    let Some((before, after)) = view.build_suggestion(caret_at_line_start) else {
        return;
    };
    let caret = range.start + before.len();
    ui.replace_text(input, range, &format!("{before}{after}"));
    ui.select_text(input, caret..caret);
    ui.focus(input);
}

fn get_pulse(view: &ReviewView, ui: &mut Ui<'_>, anchor: Option<LineRef>) -> Option<f32> {
    let until = view
        .flash_until
        .filter(|_| view.flash.is_some() && view.flash == anchor)?;
    let left = until.saturating_duration_since(Instant::now());
    let progress = 1. - left.as_secs_f32() / PULSE_DURATION.as_secs_f32();
    ui.request_repaint();
    Some(Easing::EaseInOut.at(1. - (2. * progress - 1.).abs()))
}

fn show_note_row<R>(ui: &mut Ui<'_>, gutter: f32, content: impl FnOnce(&mut Ui<'_>) -> R) -> R {
    ui.column()
        .w_fill()
        .pl(gutter)
        .pr(16)
        .py(4)
        .children(content)
}

fn show_note_card<R>(
    ui: &mut Ui<'_>,
    bar: u32,
    pulse: Option<f32>,
    content: impl FnOnce(&mut Ui<'_>, bool) -> R,
) -> (R, Response) {
    let palette = theme::get_palette(ui);
    let hovered = ui.local("card-hovered", || false);
    if hovered {
        ui.set_cursor(CursorIcon::Pointer);
    }
    let card = ui
        .row()
        .w_fill()
        .max_w(NOTE_WIDTH)
        .items_stretch()
        .rounded(6)
        .bg(theme::rgb(palette.surface))
        .overflow_hidden()
        .hover(|style| style.bg(theme::rgb(palette.hover)))
        .children_with_response(|ui| {
            if let Some(opacity) = pulse {
                ui.row()
                    .absolute()
                    .inset(0)
                    .rounded(6)
                    .bg(theme::rgba(palette.flash_line))
                    .opacity(opacity)
                    .children(|_| {});
            }
            ui.row().w(2).bg(theme::rgb(bar)).children(|_| {});
            content(ui, hovered)
        });
    ui.local_mut("card-hovered", || false, |kept| *kept = card.1.hovered());
    card
}

pub(super) fn show_barred_box<R>(
    ui: &mut Ui<'_>,
    background: u32,
    bar: u32,
    content: impl FnOnce(&mut Ui<'_>) -> R,
) -> R {
    ui.row()
        .w_fill()
        .items_stretch()
        .rounded(6)
        .bg(theme::rgb(background))
        .overflow_hidden()
        .children(|ui| {
            ui.row().w(2).bg(theme::rgb(bar)).children(|_| {});
            content(ui)
        })
}
