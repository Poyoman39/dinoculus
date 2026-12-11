use std::collections::BTreeSet;
use std::ops::Range;

use gpui::{AnyElement, div, prelude::*, px, rgb, rgba};

use crate::diff::LineRef;
use crate::review::inline_notes::{render_note_card, render_note_row};
use crate::review::panel::PanelItem;
use crate::review::threads::PlacedThread;
use crate::review::{ReviewView, Row};
use crate::scrollbar::SCROLLBAR_GUTTER;
use crate::theme::{self, Palette};

const UNPLACED_BAR_ALPHA: u32 = 0x8c;

impl ReviewView {
    pub(super) fn get_thread_row(&self, thread: usize) -> Row {
        if self.threads[thread].thread.resolved {
            Row::ResolvedThread(thread)
        } else {
            Row::Thread(thread)
        }
    }

    pub(super) fn build_unplaced_rows(&self, file: usize) -> Vec<Row> {
        let header = self
            .find_unplaced(file)
            .next()
            .map(|_| Row::UnplacedThreads(file));
        let cards = self
            .find_unplaced(file)
            .filter(|thread| self.is_thread_expanded(*thread))
            .map(Row::Thread);
        header.into_iter().chain(cards).collect()
    }

    pub(super) fn build_comment_marks(&self, palette: &Palette) -> Vec<(Range<f32>, u32)> {
        let accent = self.review.mode.get_mode_colors(palette).accent;
        let thread_lines: BTreeSet<LineRef> = self
            .threads
            .iter()
            .filter_map(|placed| placed.anchor)
            .collect();
        let total = self.rows.len().max(1) as f32;
        self.rows
            .iter()
            .enumerate()
            .flat_map(|(index, row)| {
                let (draft, thread) = match *row {
                    Row::Line(anchor) => (
                        self.comments.contains_key(&anchor),
                        thread_lines.contains(&anchor),
                    ),
                    Row::UnplacedThreads(_) => (false, true),
                    Row::File(file)
                        if self.collapsed_files.contains(&self.review.files[file].path) =>
                    {
                        (
                            self.comments.keys().any(|anchor| anchor.file == file),
                            self.threads.iter().any(|placed| placed.file == Some(file)),
                        )
                    }
                    _ => (false, false),
                };
                let span = index as f32 / total..(index + 1) as f32 / total;
                [(draft, accent), (thread, palette.github_mark)]
                    .into_iter()
                    .filter(|(present, _)| *present)
                    .map(move |(_, color)| (span.clone(), color << 8 | 0xff))
            })
            .collect()
    }

    pub(super) fn render_resolved_thread(
        &self,
        row: usize,
        thread: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let placed = &self.threads[thread];
        let author = placed
            .thread
            .comments
            .first()
            .map(|comment| comment.author.as_str())
            .unwrap_or_default();
        let replies = placed.thread.comments.len().saturating_sub(1);
        let expanded = self.is_thread_expanded(thread);
        render_note_row()
            .child(
                render_note_card(("resolved-thread", row), palette.github_mark, palette)
                    .flex_col()
                    .gap_1()
                    .on_click(cx.listener(move |view, _, _, cx| {
                        if expanded {
                            view.reveal_card(PanelItem::Thread(thread), cx)
                        } else {
                            view.toggle_thread(thread, cx)
                        }
                    }))
                    .children(self.render_pulse(placed.anchor, palette))
                    .child(
                        div()
                            .id(("resolved-summary", row))
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .text_size(px(11.5))
                            .text_color(rgb(palette.text_muted))
                            .opacity(theme::RESOLVED_OPACITY)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                cx.stop_propagation();
                                view.toggle_thread(thread, cx)
                            }))
                            .child(div().text_color(rgb(palette.github_mark)).child("✓"))
                            .child(format!("1 resolved comment · {author}"))
                            .when(replies > 0, |summary| {
                                summary.child(format!(
                                    "· {}",
                                    format_count(replies, "reply", "replies")
                                ))
                            })
                            .child(render_chevron(expanded, palette)),
                    )
                    .when(expanded, |card| {
                        card.child(self.render_thread_messages(placed, palette))
                            .child(self.render_thread_reply(thread, palette, cx))
                    }),
            )
            .into_any_element()
    }

    pub(super) fn render_unplaced_threads(
        &self,
        row: usize,
        file: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .px(px(SCROLLBAR_GUTTER))
            .pb_1()
            .child(
                div()
                    .id(("unplaced-threads", row))
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .ml_1()
                    .pl_2()
                    .border_l_2()
                    .border_color(rgba(palette.github_mark << 8 | UNPLACED_BAR_ALPHA))
                    .text_size(px(11.))
                    .text_color(rgb(palette.text_faint))
                    .cursor_pointer()
                    .hover(|style| style.text_color(rgb(palette.text_muted)))
                    .on_click(cx.listener(move |view, _, _, cx| view.toggle_unplaced(file, cx)))
                    .child(self.describe_unplaced(file))
                    .child(render_chevron(self.is_unplaced_expanded(file), palette)),
            )
            .into_any_element()
    }

    fn find_unplaced(&self, file: usize) -> impl Iterator<Item = usize> {
        self.threads
            .iter()
            .enumerate()
            .filter(move |(_, placed)| is_unplaced(placed, file))
            .map(|(index, _)| index)
    }

    fn describe_unplaced(&self, file: usize) -> String {
        let count = self.find_unplaced(file).count();
        let resolved = self
            .find_unplaced(file)
            .filter(|thread| self.threads[*thread].thread.resolved)
            .count();
        let comments = format_count(count, "comment", "comments");
        match resolved {
            0 => format!("{comments} outside the diff"),
            _ => format!("{comments} outside the diff · {resolved} resolved"),
        }
    }

    fn is_thread_expanded(&self, thread: usize) -> bool {
        self.expanded_threads
            .contains(&self.threads[thread].thread.id)
    }

    fn is_unplaced_expanded(&self, file: usize) -> bool {
        self.find_unplaced(file)
            .all(|thread| self.is_thread_expanded(thread))
    }

    fn toggle_thread(&mut self, thread: usize, cx: &mut Context<Self>) {
        let id = &self.threads[thread].thread.id;
        if !self.expanded_threads.remove(id) {
            self.expanded_threads.insert(id.clone());
        }
        self.cancel_selection(cx);
        self.remeasure_rows();
        cx.notify()
    }

    fn toggle_unplaced(&mut self, file: usize, cx: &mut Context<Self>) {
        let ids: Vec<String> = self
            .find_unplaced(file)
            .map(|thread| self.threads[thread].thread.id.clone())
            .collect();
        if self.is_unplaced_expanded(file) {
            self.expanded_threads.retain(|id| !ids.contains(id));
        } else {
            self.expanded_threads.extend(ids);
        }
        self.set_file_collapsed(file, false, cx);
        self.sync_rows();
        cx.notify()
    }
}

fn is_unplaced(placed: &PlacedThread, file: usize) -> bool {
    placed.anchor.is_none() && placed.file == Some(file)
}

fn format_count(count: usize, singular: &str, plural: &str) -> String {
    match count {
        1 => format!("1 {singular}"),
        _ => format!("{count} {plural}"),
    }
}

fn render_chevron(expanded: bool, palette: &Palette) -> impl IntoElement {
    div()
        .text_color(rgb(palette.text_faint))
        .child(if expanded { "▾" } else { "▸" })
}
