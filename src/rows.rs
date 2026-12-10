use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, Context, Corner, Div, FontWeight, HighlightStyle,
    ImgResourceLoader, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit,
    ParentElement, Pixels, Point, Resource, Stateful, Styled, StyledImage, StyledText, TextLayout,
    Window, anchored, bounce, combine_highlights, deferred, div, ease_in_out, img, point,
    prelude::*, px, rgb, rgba,
};

use crate::attention::HunkScore;
use crate::badge::{BADGE_TEXT, DECORATIONS, LABELS, Tag, render_comment_body};
use crate::button::{ButtonSize, render_button, render_small_button};
use crate::diff::{LineKind, find_old_line};
use crate::highlight::Token;
use crate::panel::PanelItem;
use crate::review::{Direction, EXPAND_STEP, LineRef, ReviewView, Row, render_comment_input};
use crate::scrollbar::SCROLLBAR_GUTTER;
use crate::search::find_line_matches;
use crate::settings::get_settings;
use crate::theme::{self, Palette};

const MARKER_WIDTH: f32 = 20.;
const NUMBER_WIDTH: f32 = 52.;
const SIGN_WIDTH: f32 = 20.;
const GUTTER_WIDTH: f32 = MARKER_WIDTH + 2. * NUMBER_WIDTH + SIGN_WIDTH;
const LINE_HEIGHT: f32 = 20.;
const NOTE_WIDTH: f32 = 720.;
pub const ATTENTION_BAR_WIDTH: f32 = 4.;
const ATTENTION_SEGMENTS: usize = 3;
const ATTENTION_HINT: &str = "Hunks scored for review attention. Grey band: stronger = look closer. It highlights only; you judge.";
const PREVIEW_HEIGHT: f32 = 360.;
pub const VIEWED_OPACITY: f32 = 0.5;
pub const PULSE_DURATION: Duration = Duration::from_millis(600);
const FIRST_FILE_HEADER_TOP_PADDING: f32 = 8.;
const FILE_HEADER_TOP_PADDING: f32 = 16.;
const STICKY_HEADER_TOP_PADDING: f32 = 4.;

impl ReviewView {
    pub fn render_row(
        &self,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(trace) = &self.trace {
            trace.count_row(describe_row(self.rows.get(row).copied()));
        }
        let palette = theme::active(cx);
        let element = match self.rows.get(row).copied() {
            Some(Row::File(file)) => {
                self.render_file_header(file, get_header_top_padding(file), palette, cx)
            }
            Some(Row::Preview(file)) => self.render_preview(file, palette, window, cx),
            Some(Row::Hunk(file, hunk)) => self.render_hunk_header(row, file, hunk, palette, cx),
            Some(Row::Line(anchor)) => self.render_line(row, anchor, palette, cx),
            Some(Row::Expanded(file, gap, line)) => {
                self.render_expanded_line(file, gap, line, palette)
            }
            Some(Row::Tail(file)) => {
                let gap = self.review.files[file].hunks.len();
                self.render_gap_row(row, file, gap, palette, cx)
                    .into_any_element()
            }
            Some(Row::Thread(thread)) => self.render_inline_thread(row, thread, palette, cx),
            Some(Row::Comment(anchor)) => self.render_inline_comment(row, anchor, palette, cx),
            Some(Row::Editor) => self.render_editor(palette, cx),
            None => div().into_any_element(),
        };
        self.wrap_dimmed_row(row, element, cx)
    }

    pub fn render_sticky_header(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let file = self.top_file()?;
        let header = self.rows.iter().position(|row| *row == Row::File(file))?;
        let top = self.list_state.logical_scroll_top();
        let scrolled_past = header < top.item_ix
            || (header == top.item_ix
                && top.offset_in_item
                    >= px(get_header_top_padding(file) - STICKY_HEADER_TOP_PADDING));
        if !scrolled_past {
            return None;
        }
        let viewport_top = self.list_state.viewport_bounds().top();
        let offset = self.rows[header + 1..]
            .iter()
            .position(|row| matches!(row, Row::File(_)))
            .and_then(|next| self.list_state.bounds_for_item(header + 1 + next))
            .map_or(px(0.), |next| {
                let sticky_height =
                    next.size.height - px(FILE_HEADER_TOP_PADDING) + px(STICKY_HEADER_TOP_PADDING);
                let pushed =
                    next.top() - viewport_top + px(FILE_HEADER_TOP_PADDING) - sticky_height;
                pushed.min(px(0.))
            });
        Some(
            div()
                .absolute()
                .top(offset)
                .left_0()
                .right_0()
                .bg(rgb(palette.card))
                .block_mouse_except_scroll()
                .child(self.render_file_header(file, STICKY_HEADER_TOP_PADDING, palette, cx))
                .into_any_element(),
        )
    }

    fn render_file_header(
        &self,
        file: usize,
        top_padding: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let diff = &self.review.files[file];
        let collapsed = self.collapsed_files.contains(&diff.path);
        let viewed = self.viewed_files.contains(&diff.path);
        let hover = palette.hover;
        div()
            .px(px(SCROLLBAR_GUTTER))
            .pt(px(top_padding))
            .pb_1()
            .child(
                div()
                    .id(("collapse-file", file))
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl_1p5()
                    .pr_1()
                    .py_1()
                    .rounded_lg()
                    .bg(rgb(palette.surface))
                    .border_1()
                    .border_color(rgb(palette.border_muted))
                    .text_size(px(12.))
                    .cursor_pointer()
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.toggle_file_collapsed(file, cx)
                    }))
                    .child(
                        div()
                            .flex_none()
                            .w(px(20.))
                            .h(px(20.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .text_color(rgb(palette.text_faint))
                            .hover(move |style| style.bg(rgb(hover)))
                            .child(if collapsed { "▸" } else { "▾" }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_3()
                            .when(viewed, |title| title.opacity(VIEWED_OPACITY))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_family(theme::MONO_FONT)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(diff.path.clone()),
                            )
                            .when(!diff.binary, |title| {
                                title
                                    .child(
                                        div()
                                            .text_color(rgb(palette.added_text))
                                            .child(format!("+{}", diff.added)),
                                    )
                                    .child(
                                        div()
                                            .text_color(rgb(palette.removed_text))
                                            .child(format!("−{}", diff.removed)),
                                    )
                            })
                            .when(diff.hunks.is_empty(), |title| {
                                title.child(
                                    div()
                                        .text_color(rgb(palette.text_muted))
                                        .child("no text changes"),
                                )
                            }),
                    )
                    .child(render_viewed_toggle(file, viewed, palette, cx)),
            )
            .into_any_element()
    }

    fn render_preview(
        &self,
        file: usize,
        palette: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(preview) = self.review.previews.get(file).and_then(Option::as_ref) else {
            return div().into_any_element();
        };
        let panes: Vec<(&'static str, &Arc<Path>)> = match (&preview.old, &preview.new) {
            (Some(old), Some(new)) => vec![("Before", old), ("After", new)],
            (None, Some(new)) => vec![("Added", new)],
            (Some(old), None) => vec![("Deleted", old)],
            (None, None) => Vec::new(),
        };
        div()
            .px(px(SCROLLBAR_GUTTER))
            .pb_2()
            .flex()
            .justify_center()
            .gap_2()
            .children(
                panes
                    .into_iter()
                    .map(|(label, path)| render_image_pane(label, path, palette, window, cx)),
            )
            .into_any_element()
    }

    fn render_hunk_header(
        &self,
        row: usize,
        file: usize,
        hunk: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.render_gap_row(row, file, hunk, palette, cx)
            .relative()
            .children(self.render_attention_bar(row, file, hunk, palette, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(self.review.files[file].hunks[hunk].header.clone()),
            )
            .into_any_element()
    }

    fn render_gap_row(
        &self,
        row: usize,
        file: usize,
        gap: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let hidden = self
            .gap_lines(file, gap)
            .map_or(0, |lines| lines.count_hidden());
        let tail = gap == self.review.files[file].hunks.len();
        let buttons: &[(&'static str, Direction)] = match (hidden, gap, tail) {
            (0, _, _) => &[],
            (1..=EXPAND_STEP, _, true) => &[("↕", Direction::Down)],
            (1..=EXPAND_STEP, _, false) => &[("↕", Direction::Up)],
            (_, 0, _) => &[("↑", Direction::Up)],
            (_, _, true) => &[("↓", Direction::Down)],
            _ => &[("↓", Direction::Down), ("↑", Direction::Up)],
        };
        let hidden_label = if hidden == 1 { "line" } else { "lines" };
        div()
            .flex()
            .items_center()
            .w_full()
            .bg(rgba(palette.hunk_line))
            .text_color(rgb(palette.text_faint))
            .font_family(theme::MONO_FONT)
            .text_size(px(11.))
            .line_height(px(LINE_HEIGHT))
            .mt_1()
            .py_0p5()
            .child(
                div()
                    .flex_none()
                    .w(px(GUTTER_WIDTH))
                    .flex()
                    .gap_1()
                    .pl(px(MARKER_WIDTH))
                    .children(buttons.iter().map(|&(glyph, direction)| {
                        render_button((glyph, row), ButtonSize::Small, true, palette)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.expand_gap(file, gap, direction, cx)
                            }))
                            .child(glyph)
                    })),
            )
            .when(hidden > 0, |header| {
                header.child(
                    div()
                        .flex_none()
                        .mr_3()
                        .child(format!("{hidden} hidden {hidden_label}")),
                )
            })
    }

    fn render_expanded_line(
        &self,
        file: usize,
        gap: usize,
        line: u32,
        palette: &'static Palette,
    ) -> AnyElement {
        let index = line
            .checked_sub(1)
            .and_then(|index| usize::try_from(index).ok());
        let source = self.full_sources.get(file).and_then(Option::as_ref);
        let text = source
            .zip(index)
            .and_then(|(source, index)| source.lines.get(index))
            .cloned()
            .unwrap_or_default();
        let spans = source
            .and_then(|source| source.spans.as_deref())
            .zip(index)
            .and_then(|(spans, index)| spans.get(index))
            .map_or(&[][..], Vec::as_slice);
        div()
            .flex()
            .w_full()
            .font_family(theme::MONO_FONT)
            .text_size(px(12.))
            .line_height(px(LINE_HEIGHT))
            .child(div().flex_none().w(px(MARKER_WIDTH)))
            .child(render_number(
                find_old_line(&self.review.files[file].hunks, gap, line),
                palette.transparent,
                palette,
            ))
            .child(render_number(Some(line), palette.transparent, palette))
            .child(div().flex_none().w(px(SIGN_WIDTH)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pr_4()
                    .child(StyledText::new(text).with_highlights(style_tokens(spans, palette))),
            )
            .into_any_element()
    }

    fn render_line(
        &self,
        row: usize,
        anchor: LineRef,
        palette: &'static Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let line = self.diff_line(anchor);
        let (background, gutter_background, word_background, sign) = match line.kind {
            LineKind::Added => (
                palette.added_line,
                palette.added_gutter,
                palette.added_word,
                "+",
            ),
            LineKind::Removed => (
                palette.removed_line,
                palette.removed_gutter,
                palette.removed_word,
                "-",
            ),
            LineKind::Context => (
                palette.transparent,
                palette.transparent,
                palette.transparent,
                " ",
            ),
        };
        let on_cursor = self.cursor == Some(anchor);
        let words = line.changes.iter().map(|range| {
            (
                range.clone(),
                HighlightStyle {
                    background_color: Some(rgba(word_background).into()),
                    ..HighlightStyle::default()
                },
            )
        });
        let spans = combine_highlights(style_tokens(self.line_spans(anchor), palette), words);
        let line_matches = find_line_matches(&self.search.matches, anchor);
        let marks = self.search.matches[line_matches.clone()]
            .iter()
            .zip(line_matches.clone())
            .map(|(occurrence, index)| {
                let color = if index == self.search.current {
                    palette.search_current
                } else {
                    palette.search_match
                };
                (
                    occurrence.range.clone(),
                    HighlightStyle {
                        background_color: Some(rgba(color).into()),
                        ..HighlightStyle::default()
                    },
                )
            });
        let selection = self
            .find_selected_range(anchor)
            .filter(|range| !range.is_empty())
            .map(|range| {
                (
                    range,
                    HighlightStyle {
                        background_color: Some(rgba(palette.accent_subtle).into()),
                        ..HighlightStyle::default()
                    },
                )
            });
        let text = StyledText::new(line.text.clone());
        let layout = text.layout().clone();
        let press_layout = layout.clone();
        let highlighted = if line_matches.is_empty() && selection.is_none() {
            text.with_highlights(spans)
        } else {
            text.with_highlights(combine_highlights(spans, marks.chain(selection)))
        };
        let selected = self
            .find_selected_lines()
            .is_some_and(|lines| lines.contains(&anchor));
        div()
            .id(("line", row))
            .group("line")
            .relative()
            .flex()
            .w_full()
            .bg(rgba(if on_cursor || selected {
                palette.accent_subtle
            } else {
                background
            }))
            .when(
                line.kind == LineKind::Context && !on_cursor && !selected,
                |row| row.hover(|style| style.bg(rgba(palette.line_hover))),
            )
            .font_family(theme::MONO_FONT)
            .text_size(px(12.))
            .line_height(px(LINE_HEIGHT))
            .on_mouse_move(cx.listener(move |view, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    view.drag_over_line(anchor, find_text_index(&layout, event.position), cx)
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _, window, cx| view.finish_selection(window, cx)),
            )
            .children((!line_matches.is_empty()).then(|| {
                div().absolute().inset_0().bg(rgba(
                    if line_matches.contains(&self.search.current) {
                        palette.search_line_current
                    } else {
                        palette.search_line
                    },
                ))
            }))
            .children(self.render_attention_bar(row, anchor.file, anchor.hunk, palette, cx))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _, _, cx| view.start_selection(anchor, false, cx)),
                    )
                    .child(self.render_markers(anchor, palette, cx))
                    .child(render_number(line.old, gutter_background, palette))
                    .child(render_number(line.new, gutter_background, palette))
                    .child(
                        div()
                            .flex_none()
                            .w(px(SIGN_WIDTH))
                            .text_center()
                            .text_color(rgb(palette.text_faint))
                            .child(sign),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pr_4()
                    .cursor_text()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                            let index = find_text_index(&press_layout, event.position);
                            if event.click_count == 2 {
                                view.select_word(anchor, index, cx)
                            } else {
                                view.start_text_selection(anchor, index, cx)
                            }
                        }),
                    )
                    .child(highlighted),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .right(px(SCROLLBAR_GUTTER))
                    .h_full()
                    .flex()
                    .items_center()
                    .invisible()
                    .group_hover("line", |style| style.visible())
                    .child(
                        render_button(("open-line", row), ButtonSize::Small, true, palette)
                            .h(px(16.))
                            .on_click(cx.listener(move |view, _, _, cx| {
                                cx.stop_propagation();
                                view.cancel_selection(cx);
                                view.release_text_selection();
                                view.open_in_editor(anchor, cx);
                            }))
                            .child(format!("Open in {}", get_settings().editor)),
                    ),
            )
            .into_any_element()
    }

    fn line_spans(&self, anchor: LineRef) -> &[(Range<usize>, Token)] {
        self.highlights
            .get(anchor.file)
            .and_then(Option::as_ref)
            .and_then(|file| file.get(anchor.hunk))
            .and_then(|hunk| hunk.get(anchor.line))
            .map_or(&[], Vec::as_slice)
    }

    fn render_markers(
        &self,
        anchor: LineRef,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let has_comment = self.comments.contains_key(&anchor);
        let thread = self
            .threads
            .iter()
            .position(|placed| placed.anchor == Some(anchor));
        let accent = self.review.mode.colors(palette).accent;
        div()
            .flex_none()
            .w(px(MARKER_WIDTH))
            .flex()
            .items_center()
            .justify_center()
            .gap_0p5()
            .when(has_comment, |markers| {
                markers.child(
                    render_marker("comment-marker", PanelItem::Comment(anchor), cx)
                        .size(px(8.))
                        .bg(rgb(accent)),
                )
            })
            .when_some(thread, |markers, thread| {
                markers.child(
                    render_marker("thread-marker", PanelItem::Thread(thread), cx)
                        .size(px(8.))
                        .border_1()
                        .border_color(rgb(palette.github_mark)),
                )
            })
            .when(!has_comment && thread.is_none(), |markers| {
                markers.child(
                    div()
                        .size(px(14.))
                        .rounded(px(3.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(palette.button))
                        .text_size(px(11.))
                        .line_height(px(14.))
                        .text_color(rgb(palette.text_muted))
                        .invisible()
                        .group_hover("line", |style| style.visible())
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |view, _, _, cx| {
                                cx.stop_propagation();
                                view.start_selection(anchor, true, cx)
                            }),
                        )
                        .child("+"),
                )
            })
    }

    fn render_inline_comment(
        &self,
        row: usize,
        anchor: LineRef,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = self
            .comments
            .get(&anchor)
            .map(|comment| comment.body.as_str())
            .unwrap_or_default();
        let accent = self.review.mode.colors(palette).accent;
        let hover = palette.hover;
        render_note_row()
            .child(
                div()
                    .id(("inline-comment", row))
                    .group("inline-comment")
                    .relative()
                    .max_w(px(NOTE_WIDTH))
                    .flex()
                    .items_start()
                    .gap_2()
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .bg(rgb(palette.surface))
                    .border_l_2()
                    .border_color(rgb(accent))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(hover)))
                    .on_click(
                        cx.listener(move |view, _, window, cx| {
                            view.open_editor(anchor, window, cx)
                        }),
                    )
                    .children(self.render_pulse(Some(anchor), palette))
                    .child(render_comment_body(
                        body,
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.5))
                            .text_color(rgb(palette.text)),
                    ))
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .gap_1()
                            .invisible()
                            .group_hover("inline-comment", |style| style.visible())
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
                    ),
            )
            .into_any_element()
    }

    fn render_inline_thread(
        &self,
        row: usize,
        thread: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(placed) = self.threads.get(thread) else {
            return div().into_any_element();
        };
        let hover = palette.hover;
        render_note_row()
            .child(
                div()
                    .id(("inline-thread", row))
                    .relative()
                    .max_w(px(NOTE_WIDTH))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_2p5()
                    .py_1p5()
                    .rounded_md()
                    .bg(rgb(palette.surface))
                    .border_l_2()
                    .border_color(rgb(palette.github_mark))
                    .cursor_pointer()
                    .hover(move |style| style.bg(rgb(hover)))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.reveal_card(PanelItem::Thread(thread), cx)
                    }))
                    .children(self.render_pulse(placed.anchor, palette))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .when(
                                placed.thread.resolved
                                    || self.resolves.contains(&placed.thread.id),
                                |comments| comments.opacity(0.55),
                            )
                            .children(placed.thread.comments.iter().map(|comment| {
                                div()
                                    .flex()
                                    .gap_2()
                                    .text_size(px(12.))
                                    .child(
                                        div()
                                            .flex_none()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(comment.author.clone()),
                                    )
                                    .child(render_comment_body(
                                        &comment.body,
                                        div().flex_1().min_w_0().text_color(rgb(palette.text_muted)),
                                    ))
                            })),
                    )
                    .child(
                        div()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(self.render_reply_box(thread, placed, true, palette, cx)),
                    ),
            )
            .into_any_element()
    }

    fn render_editor(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.editor.as_ref() else {
            return div().into_any_element();
        };
        let badge = editor.badge;
        let selected_label = badge.map(|badge| badge.label.name);
        let selected_decoration = badge
            .and_then(|badge| badge.decoration)
            .map(|decoration| decoration.name);
        render_note_row()
            .child(
                div()
                    .max_w(px(NOTE_WIDTH))
                    .p_2()
                    .rounded_lg()
                    .bg(rgb(palette.surface))
                    .border_1()
                    .border_color(rgb(palette.border_muted))
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1()
                                    .flex_1()
                                    .min_w_0()
                                    .children(LABELS.iter().map(|&label| {
                                        render_badge_chip(
                                            label,
                                            selected_label == Some(label.name),
                                            true,
                                            palette,
                                        )
                                        .on_click(cx.listener(move |view, _, _, cx| {
                                            view.toggle_badge_label(label, cx)
                                        }))
                                    }))
                                    .child(
                                        div()
                                            .flex_none()
                                            .w(px(1.))
                                            .h(px(14.))
                                            .mx_1()
                                            .bg(rgb(palette.button_divider)),
                                    )
                                    .children(DECORATIONS.iter().map(|&decoration| {
                                        render_badge_chip(
                                            decoration,
                                            selected_decoration == Some(decoration.name),
                                            badge.is_some(),
                                            palette,
                                        )
                                        .when(badge.is_some(), |chip| {
                                            chip.on_click(cx.listener(move |view, _, _, cx| {
                                                view.toggle_badge_decoration(decoration, cx)
                                            }))
                                        })
                                    })),
                            )
                            .child(
                                render_button("close-editor", ButtonSize::Small, true, palette)
                                    .on_click(cx.listener(|view, _, _, cx| view.close_editor(cx)))
                                    .child("×"),
                            ),
                    )
                    .child(render_comment_input(
                        &editor.input,
                        |view, _, cx| view.save_editor(cx),
                        |view, _, cx| view.close_editor(cx),
                        cx,
                    ))
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(palette.text_faint))
                            .child("⌘Enter to save · Esc to cancel"),
                    ),
            )
            .into_any_element()
    }

    fn render_attention_bar(
        &self,
        row: usize,
        file: usize,
        hunk: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let key = (file, hunk);
        self.attention_scores.get(&key).map(|&scored| {
            let hovered = self.attention_hovered.map(|(_, hunk)| hunk) == Some(key);
            div()
                .id(("attention-band", row))
                .absolute()
                .left_0()
                .top_0()
                .h_full()
                .w(px(ATTENTION_BAR_WIDTH))
                .bg(if hovered {
                    rgb(palette.text_muted)
                } else {
                    rgba(scored.level.to_rgba(palette.text_muted))
                })
                .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                    view.hover_attention(row, key, *hovered, cx)
                }))
                .when(
                    self.attention_hovered.map(|(hovered_row, _)| hovered_row) == Some(row),
                    |band| band.child(render_attention_tooltip(scored, palette)),
                )
        })
    }

    fn render_pulse(&self, anchor: Option<LineRef>, palette: &Palette) -> Option<impl IntoElement> {
        self.flash.filter(|flash| Some(*flash) == anchor).map(|_| {
            div()
                .absolute()
                .inset_0()
                .rounded_md()
                .bg(rgba(palette.flash_line))
                .with_animation(
                    ("pulse", self.flash_count),
                    Animation::new(PULSE_DURATION).with_easing(bounce(ease_in_out)),
                    |pulse, delta| pulse.opacity(delta),
                )
        })
    }
}

fn get_header_top_padding(file: usize) -> f32 {
    if file == 0 {
        FIRST_FILE_HEADER_TOP_PADDING
    } else {
        FILE_HEADER_TOP_PADDING
    }
}

fn render_note_row() -> gpui::Div {
    div().pl(px(GUTTER_WIDTH)).pr_4().py_1()
}

fn render_attention_tooltip(scored: HunkScore, palette: &Palette) -> impl IntoElement {
    let filled = scored.level.count_filled_segments();
    deferred(
        anchored()
            .anchor(Corner::TopLeft)
            .offset(point(px(ATTENTION_BAR_WIDTH + 8.), px(0.)))
            .snap_to_window_with_margin(px(8.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .px_2()
                    .py_1p5()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.card))
                    .shadow_md()
                    .text_size(px(12.))
                    .text_color(rgb(palette.text))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                        "Attention: {} · {}%",
                        scored.level.get_label(),
                        scored.get_percent()
                    )))
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .children((0..ATTENTION_SEGMENTS).map(|segment| {
                                div().w(px(16.)).h(px(4.)).rounded_full().bg(rgb(
                                    if segment < filled {
                                        palette.text_muted
                                    } else {
                                        palette.border
                                    },
                                ))
                            })),
                    )
                    .child(
                        div()
                            .w(px(240.))
                            .text_color(rgb(palette.text_muted))
                            .child(ATTENTION_HINT),
                    ),
            ),
    )
    .with_priority(1)
}

fn render_badge_chip(tag: Tag, selected: bool, enabled: bool, palette: &Palette) -> Stateful<Div> {
    render_button(tag.name, ButtonSize::Small, enabled, palette)
        .child(tag.name)
        .when(selected, |chip| {
            chip.bg(rgb(tag.color))
                .text_color(rgb(BADGE_TEXT))
                .hover(move |style| style.bg(rgb(tag.color)))
        })
}

fn render_viewed_toggle(
    file: usize,
    viewed: bool,
    palette: &Palette,
    cx: &mut Context<ReviewView>,
) -> impl IntoElement {
    let box_color = if viewed {
        palette.accent
    } else {
        palette.text_faint
    };
    render_button(("viewed-file", file), ButtonSize::Small, true, palette)
        .on_click(cx.listener(move |view, _, _, cx| {
            cx.stop_propagation();
            view.toggle_file_viewed(file, cx)
        }))
        .child(
            div()
                .size(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.))
                .border_1()
                .border_color(rgb(box_color))
                .when(viewed, |check| {
                    check
                        .bg(rgb(palette.accent))
                        .text_color(rgb(palette.card))
                        .text_size(px(9.))
                        .child("✓")
                }),
        )
        .child("Viewed")
}

fn render_image_pane(
    label: &'static str,
    path: &Arc<Path>,
    palette: &Palette,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> AnyElement {
    let dimensions = (path.extension().is_none_or(|extension| extension != "svg"))
        .then(|| window.get_asset::<ImgResourceLoader>(&Resource::Path(path.clone()), cx))
        .flatten()
        .and_then(Result::ok)
        .map(|image| {
            let size = image.size(0);
            format!("{}×{}", size.width.0, size.height.0)
        });
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .gap_1()
        .child(
            div()
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(palette.text_muted))
                .child(label),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .p_2()
                .rounded_md()
                .bg(rgb(palette.inset))
                .border_1()
                .border_color(rgb(palette.border_muted))
                .child(
                    img(path.clone())
                        .max_w_full()
                        .max_h(px(PREVIEW_HEIGHT))
                        .object_fit(ObjectFit::Contain),
                ),
        )
        .children(dimensions.map(|dimensions| {
            div()
                .text_size(px(11.))
                .text_color(rgb(palette.text_faint))
                .child(dimensions)
        }))
        .into_any_element()
}

fn render_number(number: Option<u32>, background: u32, palette: &Palette) -> impl IntoElement {
    div()
        .flex_none()
        .w(px(NUMBER_WIDTH))
        .pr_2()
        .text_right()
        .when(number.is_some(), |cell| cell.bg(rgba(background)))
        .text_color(rgb(palette.text_faint))
        .child(number.map(|number| number.to_string()).unwrap_or_default())
}

fn render_marker(
    id: &'static str,
    target: PanelItem,
    cx: &mut Context<ReviewView>,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex_none()
        .rounded_full()
        .cursor_pointer()
        .on_click(cx.listener(move |view, _, _, cx| {
            cx.stop_propagation();
            view.cancel_selection(cx);
            view.reveal_card(target, cx);
        }))
}

fn style_tokens(
    spans: &[(Range<usize>, Token)],
    palette: &Palette,
) -> impl Iterator<Item = (Range<usize>, HighlightStyle)> {
    spans.iter().map(|(range, token)| {
        (
            range.clone(),
            HighlightStyle {
                color: Some(rgb(palette.color_of(*token)).into()),
                ..HighlightStyle::default()
            },
        )
    })
}

fn find_text_index(layout: &TextLayout, position: Point<Pixels>) -> usize {
    layout
        .index_for_position(position)
        .unwrap_or_else(|index| index)
}

fn describe_row(row: Option<Row>) -> &'static str {
    match row {
        Some(Row::File(_)) => "file",
        Some(Row::Preview(_)) => "preview",
        Some(Row::Hunk(..)) => "hunk",
        Some(Row::Line(_)) => "line",
        Some(Row::Expanded(..)) => "expanded",
        Some(Row::Tail(_)) => "tail",
        Some(Row::Thread(_)) => "thread",
        Some(Row::Comment(_)) => "comment",
        Some(Row::Editor) => "editor",
        None => "none",
    }
}
