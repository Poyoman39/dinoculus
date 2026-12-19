use std::ops::Range;

use gpui::{
    AnyElement, Div, HighlightStyle, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point,
    Stateful, StyledText, TextLayout, UnderlineStyle, combine_highlights, div, prelude::*, px, rgb,
    rgba,
};

use crate::attention::{render_flag_band, render_flag_reason};
use crate::button::{ButtonSize, render_button};
use crate::diff::{LineKind, LineRef, find_old_line};
use crate::highlight::Token;
use crate::review::line_menu::attach_line_menu;
use crate::review::panel::PanelItem;
use crate::review::selection::find_word_range;
use crate::review::title_strip::render_pill;
use crate::review::{Direction, EXPAND_STEP, ReviewView};
use crate::search::find_line_matches;
use crate::text_zoom::{self, scaled_px};
use crate::theme::{self, Palette};

const MARKER_WIDTH: f32 = 20.;
const NUMBER_WIDTH: f32 = 52.;
const SIGN_WIDTH: f32 = 20.;
const GUTTER_WIDTH: f32 = MARKER_WIDTH + 2. * NUMBER_WIDTH + SIGN_WIDTH;
const FOLDER_GUTTER_WIDTH: f32 = MARKER_WIDTH + NUMBER_WIDTH;
pub(super) const LINE_HEIGHT: f32 = 20.;

impl ReviewView {
    pub(super) fn get_gutter_width(&self) -> f32 {
        text_zoom::scale(if self.review.folder {
            FOLDER_GUTTER_WIDTH
        } else {
            GUTTER_WIDTH
        })
    }

    pub(super) fn render_hunk_header(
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
            .children(self.review.origins.get(&(file, hunk)).map(|origin| {
                render_pill(palette)
                    .mr_2()
                    .py_0()
                    .text_color(rgb(palette.text_muted))
                    .child(origin.clone())
            }))
            .into_any_element()
    }

    pub(super) fn render_gap_row(
        &self,
        row: usize,
        file: usize,
        gap: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let hidden = self
            .get_gap_lines(file, gap)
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
            .text_size(scaled_px(11.))
            .line_height(scaled_px(LINE_HEIGHT))
            .mt_1()
            .py_0p5()
            .child(
                div()
                    .flex_none()
                    .w(px(text_zoom::scale(GUTTER_WIDTH)))
                    .flex()
                    .gap_1()
                    .pl(scaled_px(MARKER_WIDTH))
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

    pub(super) fn render_expanded_line(
        &self,
        file: usize,
        gap: usize,
        line: u32,
        palette: &Palette,
    ) -> AnyElement {
        let index = (line as usize).checked_sub(1);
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
            .text_size(scaled_px(theme::CODE_SIZE))
            .line_height(scaled_px(LINE_HEIGHT))
            .child(div().flex_none().w(scaled_px(MARKER_WIDTH)))
            .child(render_number(
                find_old_line(&self.review.files[file].hunks, gap, line),
                theme::TRANSPARENT,
                palette,
            ))
            .child(render_number(Some(line), theme::TRANSPARENT, palette))
            .child(div().flex_none().w(scaled_px(SIGN_WIDTH)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pr_4()
                    .child(StyledText::new(text).with_highlights(style_tokens(spans, palette))),
            )
            .into_any_element()
    }

    pub(super) fn render_line(
        &self,
        row: usize,
        anchor: LineRef,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let line = self.get_diff_line(anchor);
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
                theme::TRANSPARENT,
                theme::TRANSPARENT,
                theme::TRANSPARENT,
                " ",
            ),
        };
        let flag = self.attention_scores.lines.get(&anchor);
        let on_cursor = self.cursor == Some(anchor);
        let line_matches = find_line_matches(&self.search.matches, anchor);
        let underlined = self.find_underlined_word(anchor);
        let pointer = underlined.is_some();
        let highlighted = self.build_line_text(
            anchor,
            word_background,
            line_matches.clone(),
            underlined,
            palette,
        );
        let layout = highlighted.layout().clone();
        let press_text_layout = layout.clone();
        let menu_text_layout = layout.clone();
        let hover_text_layout = layout.clone();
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
            .font_family(theme::MONO_FONT)
            .text_size(scaled_px(theme::CODE_SIZE))
            .line_height(scaled_px(LINE_HEIGHT))
            .on_mouse_move(cx.listener(move |view, event: &MouseMoveEvent, _, cx| {
                if event.pressed_button == Some(MouseButton::Left) {
                    view.drag_over_line(anchor, find_text_index(&layout, event.position), cx)
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _, window, cx| view.finish_selection(window, cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |view, _, _, cx| {
                    view.cursor = Some(anchor);
                    cx.notify()
                }),
            )
            .children((!on_cursor && !selected).then(|| {
                div()
                    .absolute()
                    .inset_0()
                    .invisible()
                    .group_hover("line", Styled::visible)
                    .bg(rgba(palette.line_hover))
            }))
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
            .children(flag.map(|_| render_flag_band(palette)))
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
                    .when(!self.review.folder, |gutter| {
                        gutter.child(render_number(line.old, gutter_background, palette))
                    })
                    .child(render_number(line.new, gutter_background, palette))
                    .when(!self.review.folder, |gutter| {
                        gutter.child(
                            div()
                                .flex_none()
                                .w(scaled_px(SIGN_WIDTH))
                                .text_center()
                                .text_color(rgb(palette.text_faint))
                                .child(sign),
                        )
                    }),
            )
            .child(
                div()
                    .id("line-text")
                    .flex_1()
                    .min_w_0()
                    .pr_4()
                    .map(|cell| {
                        if pointer {
                            cell.cursor_pointer()
                        } else {
                            cell.cursor_text()
                        }
                    })
                    .on_mouse_move(cx.listener(move |view, event: &MouseMoveEvent, _, cx| {
                        let word = find_word_under(
                            &view.get_diff_line(anchor).text,
                            &hover_text_layout,
                            event.position,
                        )
                        .map(|range| (anchor, range));
                        view.track_command(event.modifiers.platform, cx);
                        view.track_hovered_word(word, cx)
                    }))
                    .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                        if !hovered
                            && view
                                .hovered_word
                                .as_ref()
                                .is_some_and(|(line, _)| *line == anchor)
                        {
                            view.track_hovered_word(None, cx)
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, event: &MouseDownEvent, window, cx| {
                            window.focus(&view.focus_handle, cx);
                            let index = find_text_index(&press_text_layout, event.position);
                            if event.modifiers.platform {
                                let text = &view.get_diff_line(anchor).text;
                                if let Some(query) =
                                    find_word_under(text, &press_text_layout, event.position)
                                        .map(|range| text[range].to_string())
                                {
                                    view.open_search(Some(query), window, cx)
                                }
                            } else if event.click_count == 2 {
                                view.select_word(anchor, index, cx)
                            } else {
                                view.start_text_selection(anchor, index, cx)
                            }
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |view, event: &MouseDownEvent, _, cx| {
                            view.select_word(
                                anchor,
                                find_text_index(&menu_text_layout, event.position),
                                cx,
                            )
                        }),
                    )
                    .child(highlighted),
            )
            .children(
                flag.map(|(reason, detail)| {
                    render_flag_reason(row, reason, detail.as_ref(), palette)
                }),
            )
            .map(|row| attach_line_menu(row, anchor, palette, cx))
            .into_any_element()
    }

    pub(super) fn track_command(&mut self, held: bool, cx: &mut Context<Self>) {
        if self.command_held != held {
            self.command_held = held;
            cx.notify();
        }
    }

    fn track_hovered_word(
        &mut self,
        word: Option<(LineRef, Range<usize>)>,
        cx: &mut Context<Self>,
    ) {
        if self.hovered_word != word {
            self.hovered_word = word;
            if self.command_held {
                cx.notify();
            }
        }
    }

    fn find_underlined_word(&self, anchor: LineRef) -> Option<Range<usize>> {
        self.hovered_word
            .as_ref()
            .filter(|(line, _)| self.command_held && *line == anchor)
            .map(|(_, range)| range.clone())
    }

    fn build_line_text(
        &self,
        anchor: LineRef,
        word_background: u32,
        line_matches: Range<usize>,
        underlined: Option<Range<usize>>,
        palette: &Palette,
    ) -> StyledText {
        let line = self.get_diff_line(anchor);
        let words = line
            .changes
            .iter()
            .map(|range| to_background_highlight(range.clone(), word_background));
        let spans = combine_highlights(style_tokens(self.get_line_spans(anchor), palette), words);
        let selection = self
            .find_selected_range(anchor)
            .filter(|range| !range.is_empty())
            .map(|range| to_background_highlight(range, palette.accent_subtle));
        let underline = underlined.map(|range| {
            (
                range,
                HighlightStyle {
                    underline: Some(UnderlineStyle {
                        thickness: px(1.),
                        ..UnderlineStyle::default()
                    }),
                    ..HighlightStyle::default()
                },
            )
        });
        let text = StyledText::new(line.text.clone());
        if line_matches.is_empty() && selection.is_none() && underline.is_none() {
            return text.with_highlights(spans);
        }
        let marks = self.search.matches[line_matches.clone()]
            .iter()
            .zip(line_matches)
            .map(|(occurrence, index)| {
                let color = if index == self.search.current {
                    palette.search_current
                } else {
                    palette.search_match
                };
                to_background_highlight(occurrence.range.clone(), color)
            });
        text.with_highlights(combine_highlights(
            spans,
            marks.chain(selection).chain(underline),
        ))
    }

    fn get_line_spans(&self, anchor: LineRef) -> &[(Range<usize>, Token)] {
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
        let accent = self.review.mode.get_mode_colors(palette).accent;
        div()
            .flex_none()
            .w(scaled_px(MARKER_WIDTH))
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
                        .size(scaled_px(14.))
                        .rounded(scaled_px(3.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(rgb(palette.button))
                        .text_size(scaled_px(11.))
                        .line_height(scaled_px(14.))
                        .text_color(rgb(palette.text_muted))
                        .invisible()
                        .group_hover("line", Styled::visible)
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
}

fn render_number(number: Option<u32>, background: u32, palette: &Palette) -> impl IntoElement {
    div()
        .flex_none()
        .w(scaled_px(NUMBER_WIDTH))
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
) -> Stateful<Div> {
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

fn to_background_highlight(range: Range<usize>, color: u32) -> (Range<usize>, HighlightStyle) {
    (
        range,
        HighlightStyle {
            background_color: Some(rgba(color).into()),
            ..HighlightStyle::default()
        },
    )
}

fn style_tokens(
    spans: &[(Range<usize>, Token)],
    palette: &Palette,
) -> impl Iterator<Item = (Range<usize>, HighlightStyle)> {
    spans.iter().map(|(range, token)| {
        (
            range.clone(),
            HighlightStyle {
                color: Some(rgb(palette.get_token_color(*token)).into()),
                ..HighlightStyle::default()
            },
        )
    })
}

fn find_word_under(
    text: &str,
    layout: &TextLayout,
    position: Point<Pixels>,
) -> Option<Range<usize>> {
    let index = layout.index_for_position(position).ok()?;
    find_word_range(text, index).filter(|range| range.contains(&index))
}

fn find_text_index(layout: &TextLayout, position: Point<Pixels>) -> usize {
    layout
        .index_for_position(position)
        .unwrap_or_else(|index| index)
}
