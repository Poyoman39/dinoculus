use std::iter::once;

use cpui::{Response, Ui};

use crate::badge::show_comment_body;
use crate::button::{ButtonSize, show_button, show_small_button};
use crate::diff::{DiffLine, LineRef, Side, get_line_position};
use crate::review::guided::set_hover_cursor;
use crate::review::{ReviewView, slice_lines, threads};
use crate::scrollbar::SCROLLBAR_GUTTER;
use crate::spinner::{SpinnerSize, show_spinner};
use crate::theme::{self, rgb, rgba};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum PanelItem {
    CommentsHeader,
    CommentsEmpty,
    Comment(LineRef),
    ThreadsHeader,
    ThreadsEmpty,
    Thread(usize),
}

#[derive(Default)]
pub(super) struct PanelUi {
    pub(super) reveal_item: Option<usize>,
}

impl ReviewView {
    pub(super) fn reveal_card(&mut self, target: PanelItem) {
        if let Some(index) = self
            .build_panel_items()
            .iter()
            .position(|item| *item == target)
        {
            self.panel_ui.reveal_item = Some(index);
        }
    }

    fn build_panel_items(&self) -> Vec<PanelItem> {
        let comment_items = self.comments.keys().copied().map(PanelItem::Comment);
        let thread_items = (0..self.threads.len()).map(PanelItem::Thread);
        once(PanelItem::CommentsHeader)
            .chain(self.comments.is_empty().then_some(PanelItem::CommentsEmpty))
            .chain(comment_items)
            .chain(once(PanelItem::ThreadsHeader))
            .chain(self.threads.is_empty().then_some(PanelItem::ThreadsEmpty))
            .chain(thread_items)
            .collect()
    }

    fn reveal_thread(&mut self, anchor: Option<LineRef>, file: Option<usize>) {
        if let Some(anchor) = anchor {
            self.pulse_line(anchor);
        } else if let Some(file) = file {
            self.set_file_collapsed(file, false);
            self.reveal_guided_file(file);
        }
    }
}

pub(super) fn show(view: &mut ReviewView, ui: &mut Ui<'_>) {
    let palette = theme::get_palette(ui);
    let items = view.build_panel_items();
    let reveal = view.panel_ui.reveal_item.take();
    ui.column()
        .fill()
        .rounded(theme::CARD_RADIUS)
        .bg(rgb(palette.card))
        .overflow_hidden()
        .children(|ui| {
            ui.scroll()
                .w_fill()
                .h_fill()
                .pl(8)
                .pr(SCROLLBAR_GUTTER)
                .py(12)
                .gap(6)
                .children(|ui| {
                    for (index, item) in items.iter().enumerate() {
                        let shown = ui.key(item, |ui| show_item(view, ui, *item));
                        if reveal == Some(index) {
                            ui.scroll_into_view(&shown);
                        }
                    }
                });
            show_footer(view, ui);
        });
}

fn show_item(view: &mut ReviewView, ui: &mut Ui<'_>, item: PanelItem) -> Response {
    match item {
        PanelItem::CommentsHeader => show_section_title(ui, "Comments", view.comments.len()),
        PanelItem::CommentsEmpty => show_note(ui, &view.review.mode.empty_hint),
        PanelItem::Comment(anchor) => show_comment_card(view, ui, anchor),
        PanelItem::ThreadsHeader => show_threads_header(view, ui),
        PanelItem::ThreadsEmpty => show_note(ui, "No review threads"),
        PanelItem::Thread(thread) => show_thread_card(view, ui, thread),
    }
}

fn show_section_title(ui: &mut Ui<'_>, title: &str, count: usize) -> Response {
    let palette = theme::get_palette(ui);
    let (_, section_title) = ui
        .row()
        .px(4)
        .gap(4)
        .text_size(12.)
        .children_with_response(|ui| {
            ui.text(title).font_semibold().text_color(rgb(palette.text));
            ui.text(format_args!("— {count}"))
                .text_color(rgb(palette.text_muted));
        });
    section_title
}

fn show_note(ui: &mut Ui<'_>, note: &str) -> Response {
    let palette = theme::get_palette(ui);
    let (_, shown) = ui.row().px(4).children_with_response(|ui| {
        ui.text(note)
            .text_size(12.)
            .text_color(rgb(palette.text_muted));
    });
    shown
}

fn show_location(ui: &mut Ui<'_>, location: &str) {
    let palette = theme::get_palette(ui);
    ui.text(location)
        .mono()
        .text_size(11.)
        .text_color(rgb(palette.text_muted))
        .truncate();
}

fn show_comment_card(view: &mut ReviewView, ui: &mut Ui<'_>, anchor: LineRef) -> Response {
    let palette = theme::get_palette(ui);
    let accent = view.review.mode.get_mode_colors(palette).accent;
    let start = view.comments[&anchor].start;
    let location = format_location(
        &view.review.files[anchor.file].path,
        view.get_diff_line(anchor),
    );
    let quote = slice_lines(&view.review.files, start, anchor)
        .iter()
        .map(|line| line.text.trim())
        .collect::<Vec<&str>>()
        .join("\n");
    let original = view.get_draft_original(anchor);
    let (_, card) = ui
        .row()
        .w_fill()
        .items_stretch()
        .rounded(8)
        .bg(rgb(palette.surface))
        .overflow_hidden()
        .hover(|style| style.bg(rgb(palette.hover)))
        .children_with_response(|ui| {
            ui.row().w(2).bg(rgb(accent));
            ui.column().w_fill().px(8).py(8).gap(6).children(|ui| {
                show_location(ui, &location);
                let quote = quote.trim();
                if !quote.is_empty() {
                    ui.row()
                        .w_fill()
                        .px(6)
                        .py(2)
                        .rounded_md()
                        .bg(rgb(palette.inset))
                        .children(|ui| {
                            ui.text(quote)
                                .mono()
                                .text_size(11.)
                                .text_color(rgb(palette.text_muted))
                                .truncate();
                        });
                }
                ui.column()
                    .w_fill()
                    .text_color(rgb(palette.text))
                    .children(|ui| {
                        show_comment_body(ui, &view.comments[&anchor].body, original.as_deref())
                    });
                show_comment_actions(view, ui, anchor);
            });
        });
    set_hover_cursor(ui, &card);
    if card.clicked() {
        view.pulse_line(anchor);
    }
    card
}

fn show_threads_header(view: &mut ReviewView, ui: &mut Ui<'_>) -> Response {
    let refresh_label = if view.loading {
        "Loading…"
    } else {
        "↻ Refresh"
    };
    let (refresh_clicked, header) = ui
        .row()
        .w_fill()
        .pt(20)
        .gap(8)
        .children_with_response(|ui| {
            show_section_title(ui, "Threads", view.threads.len());
            ui.spacer();
            if view.commands.load.is_none() {
                return false;
            }
            ui.row().px(4).gap(4).children(|ui| {
                if view.loading {
                    show_spinner(ui, SpinnerSize::Small);
                }
                ui.rich_text(|text| {
                    text.link(refresh_label, ());
                })
                .text_size(12.)
                .clicked_key()
                .is_some()
            })
        });
    if refresh_clicked {
        view.reload();
    }
    header
}

fn show_thread_card(view: &mut ReviewView, ui: &mut Ui<'_>, thread: usize) -> Response {
    let palette = theme::get_palette(ui);
    let placed = &view.threads[thread];
    let location = placed.thread.line.map_or_else(
        || placed.thread.path.clone(),
        |line| format!("{}:{line}", placed.thread.path),
    );
    let (anchor, file) = (placed.anchor, placed.file);
    let marked = view.resolves.contains(&placed.thread.id);
    let settled = placed.thread.resolved || marked;
    let (_, card) = ui
        .column()
        .w_fill()
        .px(10)
        .py(8)
        .gap(6)
        .rounded(8)
        .bg(rgb(palette.surface))
        .children_with_response(|ui| {
            let (_, location_row) = ui.row().w_fill().gap(8).children_with_response(|ui| {
                show_location(ui, &location);
                if settled {
                    ui.row()
                        .px(6)
                        .rounded_full()
                        .bg(rgb(palette.button))
                        .children(|ui| {
                            ui.text(if marked { "To resolve" } else { "Resolved" })
                                .text_size(10.)
                                .text_color(rgb(palette.text_muted));
                        });
                }
            });
            if file.is_some() {
                set_hover_cursor(ui, &location_row);
                if location_row.clicked() {
                    view.reveal_thread(anchor, file);
                }
            }
            let placed = &view.threads[thread];
            ui.column()
                .w_fill()
                .gap(8)
                .when(settled, |messages| {
                    messages.opacity(theme::RESOLVED_OPACITY)
                })
                .children(|ui| {
                    for (position, comment) in placed.thread.comments.iter().enumerate() {
                        let original = placed.get_original(&comment.body);
                        ui.column()
                            .w_fill()
                            .gap(2)
                            .when(position > 0, |reply| {
                                reply.px(8).py(6).rounded_md().bg(rgb(palette.inset))
                            })
                            .children(|ui| {
                                ui.row().gap(8).text_size(11.).children(|ui| {
                                    ui.text(&comment.author).font_semibold();
                                    ui.text(comment.created_at.get(..10).unwrap_or_default())
                                        .text_color(rgb(palette.text_faint));
                                });
                                show_comment_body(ui, &comment.body, original.as_deref());
                            });
                    }
                });
            threads::show_reply_box(view, ui, thread, false);
        });
    card
}

fn show_footer(view: &mut ReviewView, ui: &mut Ui<'_>) {
    let palette = theme::get_palette(ui);
    let colors = view.review.mode.get_mode_colors(palette);
    let count = view.count_pending();
    let enabled = view.can_submit();
    let label = if view.sending {
        "Sending…".to_string()
    } else {
        view.get_submit_label()
    };
    ui.row().w_fill().h(1).bg(rgb(palette.border_muted));
    let submit = ui.row().w_fill().p(8).gap(8).children(|ui| {
        if let Some(error) = &view.error {
            ui.text(error)
                .text_size(12.)
                .text_color(rgb(palette.removed_text))
                .truncate()
                .w_fill();
        } else {
            ui.spacer();
        }
        show_button(ui, ButtonSize::Regular, enabled, |ui| {
            ui.row().size(7, 7).rounded_full().bg(rgb(colors.accent));
            ui.text(&label);
            ui.row()
                .px(6)
                .rounded_full()
                .bg(rgba(colors.tint))
                .children(|ui| {
                    ui.text(count).text_size(11.).text_color(rgb(colors.accent));
                });
        })
    });
    if submit.clicked() {
        view.open_submit_modal();
    }
}

pub(super) fn show_comment_actions(view: &mut ReviewView, ui: &mut Ui<'_>, anchor: LineRef) {
    ui.row().gap(4).children(|ui| {
        if show_small_button(ui, "Edit").clicked() {
            view.open_comment_editor(anchor);
        }
        if show_small_button(ui, "Delete").clicked() {
            view.delete_comment(anchor);
        }
    });
}

fn format_location(path: &str, line: &DiffLine) -> String {
    let (side, number) = get_line_position(line);
    let number = number.unwrap_or_default();
    match side {
        Side::Left => format!("{path}:{number} (removed)"),
        Side::Right => format!("{path}:{number}"),
    }
}
