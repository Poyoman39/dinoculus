use std::iter::once;

use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, IntoElement, ParentElement, SharedString,
    Styled, div, prelude::*, px, rgb, rgba,
};

use crate::badge::render_comment_body;
use crate::button::{ButtonSize, render_button, render_small_button};
use crate::diff::{DiffLine, LineRef, Side, get_line_position};
use crate::load::ThreadComment;
use crate::review::threads::PlacedThread;
use crate::review::{ReviewView, render_corner_mask, slice_lines};
use crate::scrollbar::{SCROLLBAR_GUTTER, ScrollSource, render_scrollbar_for};
use crate::spinner::{SpinnerSize, render_spinner};
use crate::theme::{self, Palette};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PanelItem {
    CommentsHeader,
    CommentsEmpty,
    CommentGroup { file: usize },
    Comment(LineRef),
    ThreadsHeader,
    ThreadsEmpty,
    ThreadGroup { first_thread: usize },
    Thread(usize),
}

impl ReviewView {
    pub(super) fn reveal_card(&mut self, target: PanelItem, cx: &mut Context<Self>) {
        if let Some(index) = self
            .build_panel_items()
            .iter()
            .position(|item| *item == target)
        {
            self.panel_scroll.scroll_to_item(index);
            cx.notify();
        }
    }

    pub(super) fn render_panel(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let items = self.build_panel_items();
        div()
            .flex_none()
            .w(px(self.panel_width))
            .h_full()
            .flex()
            .flex_col()
            .relative()
            .rounded(px(theme::CARD_RADIUS))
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
                    .children(render_scrollbar_for(
                        ScrollSource::Element(self.panel_scroll.clone()),
                        "panel-card",
                        SCROLLBAR_GUTTER,
                        palette,
                        cx,
                    )),
            )
            .child(self.render_footer(palette, cx))
            .child(render_corner_mask(palette))
    }

    fn build_panel_items(&self) -> Vec<PanelItem> {
        let anchors: Vec<LineRef> = self.comments.keys().copied().collect();
        let comment_items = anchors.chunk_by(|a, b| a.file == b.file).flat_map(|group| {
            once(PanelItem::CommentGroup {
                file: group[0].file,
            })
            .chain(group.iter().copied().map(PanelItem::Comment))
        });
        let thread_indices: Vec<usize> = (0..self.threads.len()).collect();
        let thread_items = thread_indices
            .chunk_by(|a, b| self.threads[*a].thread.path == self.threads[*b].thread.path)
            .flat_map(|group| {
                once(PanelItem::ThreadGroup {
                    first_thread: group[0],
                })
                .chain(group.iter().copied().map(PanelItem::Thread))
            });
        once(PanelItem::CommentsHeader)
            .chain(self.comments.is_empty().then_some(PanelItem::CommentsEmpty))
            .chain(comment_items)
            .chain(once(PanelItem::ThreadsHeader))
            .chain(self.threads.is_empty().then_some(PanelItem::ThreadsEmpty))
            .chain(thread_items)
            .collect()
    }

    fn render_panel_item(
        &self,
        index: usize,
        item: PanelItem,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match item {
            PanelItem::CommentsHeader => {
                render_section_title("Comments", self.comments.len(), palette).into_any_element()
            }
            PanelItem::CommentsEmpty => {
                render_note(self.review.mode.empty_hint.clone().into(), palette)
            }
            PanelItem::CommentGroup { file } => {
                render_group(self.review.files[file].path.clone(), palette)
            }
            PanelItem::Comment(anchor) => self.render_comment_card(index, anchor, palette, cx),
            PanelItem::ThreadsHeader => self.render_threads_header(palette, cx),
            PanelItem::ThreadsEmpty => render_note("No review threads".into(), palette),
            PanelItem::ThreadGroup { first_thread } => render_group(
                self.threads[first_thread].thread.path.clone().into(),
                palette,
            ),
            PanelItem::Thread(thread) => {
                self.render_thread_card(index, thread, &self.threads[thread], palette, cx)
            }
        }
    }

    fn render_comment_card(
        &self,
        index: usize,
        anchor: LineRef,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let line = self.get_diff_line(anchor);
        let comment = &self.comments[&anchor];
        let quote = slice_lines(&self.review.files, comment.start, anchor)
            .iter()
            .map(|line| line.text.trim())
            .collect::<Vec<&str>>()
            .join("\n");
        let quote = quote.trim();
        let body = comment.body.as_str();
        render_card(("comment-card", index), palette)
            .border_l_2()
            .border_color(rgb(self.review.mode.get_mode_colors(palette).accent))
            .cursor_pointer()
            .hover(|style| style.bg(rgb(palette.hover)))
            .on_click(cx.listener(move |view, _, _, cx| view.pulse_line(anchor, cx)))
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
                self.get_draft_original(anchor),
                div().text_color(rgb(palette.text)),
            ))
            .child(render_comment_actions(anchor, palette, cx))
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
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(px(12.))
                        .text_color(rgb(palette.accent))
                        .cursor_pointer()
                        .hover(Styled::underline)
                        .on_click(cx.listener(|view, _, window, cx| view.reload(window, cx)))
                        .when(self.loading, |link| {
                            link.child(render_spinner("refresh-spinner", SpinnerSize::Small))
                        })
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
        let location = placed.thread.line.map_or_else(
            || placed.thread.path.clone(),
            |line| format!("{}:{line}", placed.thread.path),
        );
        let anchor = placed.anchor;
        let file = placed.file;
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
                    .when(file.is_some(), |row| {
                        row.cursor_pointer()
                            .hover(|style| style.text_color(rgb(palette.accent)))
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.reveal_thread(anchor, file, cx)
                            }))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .when(placed.thread.resolved || marked, |comments| {
                        comments.opacity(theme::RESOLVED_OPACITY)
                    })
                    .children(placed.thread.comments.iter().enumerate().map(
                        |(position, comment)| {
                            render_thread_message(
                                comment,
                                placed.get_original(&comment.body),
                                palette,
                            )
                            .when(position > 0, |reply| {
                                reply.px_2().py_1p5().rounded_md().bg(rgb(palette.inset))
                            })
                        },
                    )),
            )
            .child(self.render_reply_box(thread, placed, false, palette, cx))
            .into_any_element()
    }

    fn reveal_thread(
        &mut self,
        anchor: Option<LineRef>,
        file: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        if let Some(anchor) = anchor {
            self.pulse_line(anchor, cx);
        } else if let Some(file) = file {
            self.set_file_collapsed(file, false, cx);
            self.reveal_guided_file(file, cx);
        }
    }

    pub(super) fn render_reply_box(
        &self,
        thread: usize,
        placed: &PlacedThread,
        inline: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(body) = self.replies.get(&placed.thread.id) {
            return self.render_draft_reply(thread, placed, body, inline, palette, cx);
        }
        let reply = placed.get_reply(inline);
        let filled = !reply.read(cx).value().trim().is_empty();
        div()
            .flex()
            .items_start()
            .gap_1()
            .child(
                self.render_comment_input(
                    reply,
                    move |view, window, cx| view.save_reply(thread, inline, window, cx),
                    move |view, window, cx| view.cancel_reply(thread, inline, window, cx),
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
                        view.save_reply(thread, inline, window, cx)
                    }),
                ))
            })
            .children(self.render_resolve_button(placed, palette, cx))
            .into_any_element()
    }

    fn render_draft_reply(
        &self,
        thread: usize,
        placed: &PlacedThread,
        body: &str,
        inline: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py_1p5()
            .rounded_md()
            .bg(rgb(palette.inset))
            .border_l_2()
            .border_color(rgb(self.review.mode.get_mode_colors(palette).accent))
            .child(render_message_header(
                self.review
                    .viewer
                    .clone()
                    .unwrap_or_else(|| "You".to_string())
                    .into(),
                "Draft".into(),
                palette,
            ))
            .child(render_comment_body(body, placed.get_original(body), div()))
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
                        cx.listener(move |view, _, _, cx| view.delete_reply(thread, cx)),
                    ))
                    .children(self.render_resolve_button(placed, palette, cx)),
            )
            .into_any_element()
    }

    fn render_resolve_button(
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

    fn render_footer(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = self.review.mode.get_mode_colors(palette);
        let count = self.count_pending();
        let enabled = !self.sending && count > 0;
        let label = if self.sending {
            "Sending…".to_string()
        } else {
            self.get_submit_label()
        };
        div()
            .flex_none()
            .p_2()
            .flex()
            .items_center()
            .gap_2()
            .border_t_1()
            .border_color(rgb(palette.border_muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .truncate()
                    .children(
                        self.error
                            .clone()
                            .map(|text| div().text_color(rgb(palette.removed_text)).child(text)),
                    ),
            )
            .child(
                render_button("submit", ButtonSize::Regular, enabled, palette)
                    .when(enabled, |button| {
                        button.on_click(
                            cx.listener(|view, _, window, cx| view.open_submit_modal(window, cx)),
                        )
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
            )
    }
}

fn format_location(path: &str, line: &DiffLine) -> String {
    let (side, number) = get_line_position(line);
    let number = number.unwrap_or_default();
    match side {
        Side::Left => format!("{path}:{number} (removed)"),
        Side::Right => format!("{path}:{number}"),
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

fn render_thread_message(
    comment: &ThreadComment,
    original: Option<String>,
    palette: &Palette,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(render_message_header(
            comment.author.clone().into(),
            comment
                .created_at
                .get(..10)
                .unwrap_or_default()
                .to_string()
                .into(),
            palette,
        ))
        .child(render_comment_body(&comment.body, original, div()))
}

fn render_message_header(author: SharedString, detail: SharedString, palette: &Palette) -> Div {
    div()
        .flex()
        .gap_2()
        .text_size(px(11.))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(author))
        .child(div().text_color(rgb(palette.text_faint)).child(detail))
}

pub(super) fn render_comment_actions(
    anchor: LineRef,
    palette: &Palette,
    cx: &mut Context<ReviewView>,
) -> Div {
    div()
        .flex()
        .gap_1()
        .child(render_small_button(
            "edit",
            "Edit",
            palette,
            cx.listener(move |view, _, window, cx| {
                cx.stop_propagation();
                view.open_comment_editor(anchor, window, cx);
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
        ))
}

fn render_note(note: SharedString, palette: &Palette) -> AnyElement {
    div()
        .px_1()
        .text_size(px(12.))
        .text_color(rgb(palette.text_muted))
        .child(note)
        .into_any_element()
}
