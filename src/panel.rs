use std::iter::once;

use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, IntoElement, ParentElement, SharedString,
    Styled, div, prelude::*, px, rgb, rgba,
};

use crate::badge::render_comment_body;
use crate::button::{ButtonSize, Segment, render_button, render_segmented, render_small_button};
use crate::diff::{DiffLine, LineKind};
use crate::load::ThreadComment;
use crate::mode::describe_event;
use crate::review::{LineRef, PlacedThread, ReviewView, Status, render_comment_input};
use crate::scrollbar::{SCROLLBAR_GUTTER, ScrollSource};
use crate::theme::{self, Palette};

pub const PANEL_WIDTH: f32 = 340.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PanelItem {
    CommentsHeader,
    CommentsHint,
    CommentGroup(usize),
    Comment(LineRef),
    ThreadsHeader,
    ThreadsNote,
    ThreadGroup(usize),
    Thread(usize),
}

impl ReviewView {
    pub fn reveal_card(&mut self, target: PanelItem, cx: &mut Context<Self>) {
        if let Some(index) = self
            .build_panel_items()
            .iter()
            .position(|item| *item == target)
        {
            self.panel_scroll.scroll_to_item(index);
            cx.notify();
        }
    }

    pub fn render_panel(
        &self,
        palette: &'static Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let items = self.build_panel_items();
        div()
            .flex_none()
            .w(px(self.panel_width))
            .h_full()
            .flex()
            .flex_col()
            .rounded(px(theme::CARD_RADIUS))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.card))
            .overflow_hidden()
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("panel")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.panel_scroll)
                            .pl_2()
                            .pr(px(SCROLLBAR_GUTTER))
                            .py_3()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .children(items.iter().enumerate().map(|(index, item)| {
                                self.render_panel_item(index, *item, palette, cx)
                            })),
                    )
                    .children(self.render_scrollbar_for(
                        ScrollSource::Element(self.panel_scroll.clone()),
                        "panel-card",
                        palette,
                        cx,
                    )),
            )
            .child(self.render_footer(palette, cx))
    }

    fn build_panel_items(&self) -> Vec<PanelItem> {
        let anchors: Vec<LineRef> = self.comments.keys().copied().collect();
        let comment_items = anchors.chunk_by(|a, b| a.file == b.file).flat_map(|group| {
            once(PanelItem::CommentGroup(group[0].file))
                .chain(group.iter().copied().map(PanelItem::Comment))
        });
        let thread_indices: Vec<usize> = (0..self.threads.len()).collect();
        let thread_items = thread_indices
            .chunk_by(|a, b| self.threads[*a].thread.path == self.threads[*b].thread.path)
            .flat_map(|group| {
                once(PanelItem::ThreadGroup(group[0]))
                    .chain(group.iter().copied().map(PanelItem::Thread))
            });
        once(PanelItem::CommentsHeader)
            .chain(self.comments.is_empty().then_some(PanelItem::CommentsHint))
            .chain(comment_items)
            .chain(once(PanelItem::ThreadsHeader))
            .chain(self.threads.is_empty().then_some(PanelItem::ThreadsNote))
            .chain(thread_items)
            .collect()
    }

    fn render_panel_item(
        &self,
        index: usize,
        item: PanelItem,
        palette: &'static Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match item {
            PanelItem::CommentsHeader => {
                render_section_title("Comments", self.comments.len(), palette).into_any_element()
            }
            PanelItem::CommentsHint => {
                render_note(self.review.mode.empty_hint.clone().into(), palette)
            }
            PanelItem::CommentGroup(file) => {
                render_group(self.review.files[file].path.clone(), palette)
            }
            PanelItem::Comment(anchor) => self.render_comment_card(index, anchor, palette, cx),
            PanelItem::ThreadsHeader => self.render_threads_header(palette, cx),
            PanelItem::ThreadsNote => render_note("No review threads".into(), palette),
            PanelItem::ThreadGroup(thread) => self
                .threads
                .get(thread)
                .map(|placed| render_group(placed.thread.path.clone().into(), palette))
                .unwrap_or_else(|| div().into_any_element()),
            PanelItem::Thread(thread) => self
                .threads
                .get(thread)
                .map(|placed| self.render_thread_card(index, thread, placed, palette, cx))
                .unwrap_or_else(|| div().into_any_element()),
        }
    }

    fn render_comment_card(
        &self,
        index: usize,
        anchor: LineRef,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let line = self.diff_line(anchor);
        let comment = self.comments.get(&anchor);
        let quote = comment
            .map(|comment| {
                self.slice_lines(comment.start, anchor)
                    .iter()
                    .map(|line| line.text.trim())
                    .collect::<Vec<&str>>()
                    .join("\n")
            })
            .unwrap_or_default();
        let quote = quote.trim();
        let body = comment
            .map(|comment| comment.body.as_str())
            .unwrap_or_default();
        let hover = palette.hover;
        render_card(("comment-card", index), palette)
            .border_l_2()
            .border_color(rgb(self.review.mode.colors(palette).accent))
            .cursor_pointer()
            .hover(move |style| style.bg(rgb(hover)))
            .on_click(cx.listener(move |view, _, _, cx| view.reveal_line(anchor, cx)))
            .child(render_location(
                format_location(&self.review.files[anchor.file].path, line),
                palette,
            ))
            .when(!quote.is_empty(), |card| {
                card.child(
                    div()
                        .px_1p5()
                        .py_0p5()
                        .rounded_md()
                        .bg(rgb(palette.inset))
                        .font_family(theme::MONO_FONT)
                        .text_size(px(11.))
                        .text_color(rgb(palette.text_muted))
                        .truncate()
                        .child(SharedString::from(quote.to_string())),
                )
            })
            .child(render_comment_body(
                body,
                div().text_color(rgb(palette.text)),
            ))
            .child(
                div()
                    .flex()
                    .gap_1()
                    .child(render_small_button(
                        "edit",
                        "Edit",
                        palette,
                        cx.listener(move |view, _, window, cx| {
                            cx.stop_propagation();
                            view.open_editor(anchor, window, cx);
                        }),
                    ))
                    .child(render_small_button(
                        "delete",
                        "Delete",
                        palette,
                        cx.listener(move |view, _, _, cx| {
                            cx.stop_propagation();
                            view.delete_comment(anchor, cx);
                        }),
                    )),
            )
            .into_any_element()
    }

    fn render_threads_header(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let refresh_label = if self.loading {
            "Loading…"
        } else {
            "↻ Refresh"
        };
        div()
            .pt_5()
            .flex()
            .items_center()
            .gap_2()
            .child(render_section_title("Threads", self.threads.len(), palette))
            .child(div().flex_1())
            .when(self.commands.load.is_some(), |header| {
                header.child(
                    div()
                        .id("refresh")
                        .px_1()
                        .text_size(px(12.))
                        .text_color(rgb(palette.accent))
                        .cursor_pointer()
                        .hover(|style| style.underline())
                        .on_click(cx.listener(|view, _, window, cx| view.reload(window, cx)))
                        .child(refresh_label),
                )
            })
            .into_any_element()
    }

    fn render_thread_card(
        &self,
        index: usize,
        thread: usize,
        placed: &PlacedThread,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let location = placed
            .thread
            .line
            .map(|line| format!("{}:{line}", placed.thread.path))
            .unwrap_or_else(|| placed.thread.path.clone());
        let anchor = placed.anchor;
        let accent = palette.accent;
        let marked = self.resolves.contains(&placed.thread.id);
        render_card(("thread-card", index), palette)
            .child(
                div()
                    .id("thread-location")
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(render_location(location, palette))
                    .when(placed.thread.resolved || marked, |row| {
                        row.child(
                            div()
                                .px_1p5()
                                .rounded_full()
                                .bg(rgb(palette.button))
                                .text_size(px(10.))
                                .text_color(rgb(palette.text_muted))
                                .child(if marked { "To resolve" } else { "Resolved" }),
                        )
                    })
                    .when_some(anchor, |row, anchor| {
                        row.cursor_pointer()
                            .hover(move |style| style.text_color(rgb(accent)))
                            .on_click(
                                cx.listener(move |view, _, _, cx| view.reveal_line(anchor, cx)),
                            )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .when(placed.thread.resolved || marked, |comments| {
                        comments.opacity(0.55)
                    })
                    .children(placed.thread.comments.iter().enumerate().map(
                        |(position, comment)| {
                            render_thread_message(comment, palette).when(position > 0, |reply| {
                                reply.px_2().py_1p5().rounded_md().bg(rgb(palette.inset))
                            })
                        },
                    )),
            )
            .child(self.render_reply_box(thread, placed, false, palette, cx))
            .into_any_element()
    }

    pub fn render_reply_box(
        &self,
        thread: usize,
        placed: &PlacedThread,
        inline: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let thread_id = placed.thread.id.clone();
        match self.replies.get(&placed.thread.id) {
            Some(body) => div()
                .flex()
                .flex_col()
                .gap_1()
                .px_2()
                .py_1p5()
                .rounded_md()
                .bg(rgb(palette.inset))
                .border_l_2()
                .border_color(rgb(self.review.mode.colors(palette).accent))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .text_size(px(11.))
                        .child(
                            div().font_weight(FontWeight::SEMIBOLD).child(
                                self.review
                                    .viewer
                                    .clone()
                                    .unwrap_or_else(|| "You".to_string()),
                            ),
                        )
                        .child(div().text_color(rgb(palette.text_faint)).child("Draft")),
                )
                .child(render_comment_body(body, div()))
                .child(
                    div()
                        .flex()
                        .gap_1()
                        .child(render_small_button(
                            "edit-reply",
                            "Edit",
                            palette,
                            cx.listener(move |view, _, window, cx| {
                                view.edit_reply(thread, inline, window, cx)
                            }),
                        ))
                        .child(render_small_button(
                            "delete-reply",
                            "Delete",
                            palette,
                            cx.listener(move |view, _, _, cx| view.delete_reply(&thread_id, cx)),
                        ))
                        .children(self.render_resolve_button(placed, palette, cx)),
                )
                .into_any_element(),
            None => {
                let reply = if inline {
                    &placed.inline_reply
                } else {
                    &placed.reply
                };
                let saved = reply.clone();
                let cancelled = reply.clone();
                let submitted = reply.clone();
                let submit_id = thread_id.clone();
                let filled = !reply.read(cx).value().trim().is_empty();
                div()
                    .flex()
                    .items_start()
                    .gap_1()
                    .child(
                        render_comment_input(
                            reply,
                            move |view, window, cx| {
                                view.save_reply(thread_id.clone(), &saved, window, cx)
                            },
                            move |view, window, cx| view.cancel_reply(&cancelled, window, cx),
                            cx,
                        )
                        .flex_1()
                        .min_w_0(),
                    )
                    .when(filled, |row| {
                        row.child(render_small_button(
                            "submit-reply",
                            "Submit",
                            palette,
                            cx.listener(move |view, _, window, cx| {
                                view.save_reply(submit_id.clone(), &submitted, window, cx)
                            }),
                        ))
                    })
                    .children(self.render_resolve_button(placed, palette, cx))
                    .into_any_element()
            }
        }
    }

    pub fn render_resolve_button(
        &self,
        placed: &PlacedThread,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        (!placed.thread.resolved).then(|| {
            let thread_id = placed.thread.id.clone();
            let label = if self.resolves.contains(&thread_id) {
                "Unresolve"
            } else {
                "Resolve"
            };
            render_small_button(
                "resolve-thread",
                label,
                palette,
                cx.listener(move |view, _, _, cx| {
                    cx.stop_propagation();
                    view.toggle_resolve(&thread_id, cx)
                }),
            )
            .into_any_element()
        })
    }

    fn render_footer(&self, palette: &'static Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.review.mode.colors(palette);
        let count = self.pending_count();
        let enabled = !self.sending && count > 0;
        let label = if self.sending {
            "Sending…".to_string()
        } else {
            self.get_submit_label()
        };
        let status = self.status.as_ref().map(|status| match status {
            Status::Failed(text) => (palette.removed_text, text.clone()),
        });
        div()
            .flex_none()
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .border_t_1()
            .border_color(rgb(palette.border_muted))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.))
                            .truncate()
                            .children(
                                status
                                    .map(|(color, text)| div().text_color(rgb(color)).child(text)),
                            ),
                    )
                    .child(
                        render_button("submit", ButtonSize::Regular, enabled, palette)
                            .when(enabled, |button| {
                                button.on_click(cx.listener(|view, _, window, cx| {
                                    view.open_submit_modal(window, cx)
                                }))
                            })
                            .child(div().size(px(7.)).rounded_full().bg(rgb(colors.accent)))
                            .child(label)
                            .child(
                                div()
                                    .px_1p5()
                                    .rounded_full()
                                    .bg(rgba(colors.tint))
                                    .text_color(rgb(colors.accent))
                                    .text_size(px(11.))
                                    .child(count.to_string()),
                            ),
                    ),
            )
    }

    fn get_submit_label(&self) -> String {
        self.commands
            .submit
            .as_ref()
            .map_or_else(|| "Print to stdout".to_string(), |_| self.review.mode.submit_label.clone())
    }

    pub fn render_submit_modal(
        &self,
        palette: &'static Palette,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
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
        Some(
            div()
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
                        .w(px(420.))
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
                                .child(render_comment_input(
                                    &modal.input,
                                    |view, window, cx| view.submit(window, cx),
                                    |view, _, cx| view.close_submit_modal(cx),
                                    cx,
                                )),
                        )
                        .when(!segments.is_empty(), |card| {
                            card.child(render_segmented("event", segments, palette))
                        })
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
                                .child(render_small_button(
                                    "submit-modal-submit",
                                    "Submit",
                                    palette,
                                    cx.listener(|view, _, window, cx| view.submit(window, cx)),
                                )),
                        ),
                ),
        )
    }
}

fn format_location(path: &str, line: &DiffLine) -> String {
    match line.kind {
        LineKind::Removed => format!("{path}:{} (removed)", line.old.unwrap_or_default()),
        LineKind::Added | LineKind::Context => {
            format!("{path}:{}", line.new.unwrap_or_default())
        }
    }
}

fn render_card(id: impl Into<ElementId>, palette: &Palette) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px_2p5()
        .py_2()
        .flex()
        .flex_col()
        .gap_1p5()
        .rounded_lg()
        .bg(rgb(palette.surface))
}

fn render_section_title(title: &'static str, count: usize, palette: &Palette) -> impl IntoElement {
    div()
        .px_1()
        .flex()
        .gap_1()
        .text_size(px(12.))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(palette.text))
                .child(title),
        )
        .child(
            div()
                .text_color(rgb(palette.text_muted))
                .child(format!("— {count}")),
        )
}

fn render_group(path: SharedString, palette: &Palette) -> AnyElement {
    div()
        .px_1()
        .pt_1p5()
        .font_family(theme::MONO_FONT)
        .text_size(px(11.))
        .text_color(rgb(palette.text_faint))
        .truncate()
        .child(path)
        .into_any_element()
}

fn render_location(location: String, palette: &Palette) -> impl IntoElement {
    div()
        .font_family(theme::MONO_FONT)
        .text_size(px(11.))
        .text_color(rgb(palette.text_muted))
        .truncate()
        .child(location)
}

fn render_thread_message(comment: &ThreadComment, palette: &Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .flex()
                .gap_2()
                .text_size(px(11.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(comment.author.clone()),
                )
                .child(
                    div()
                        .text_color(rgb(palette.text_faint))
                        .child(comment.created_at.get(..10).unwrap_or_default().to_string()),
                ),
        )
        .child(render_comment_body(&comment.body, div()))
}

fn render_note(note: SharedString, palette: &Palette) -> AnyElement {
    div()
        .px_1()
        .text_size(px(12.))
        .text_color(rgb(palette.text_muted))
        .child(note)
        .into_any_element()
}
