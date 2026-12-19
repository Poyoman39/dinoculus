use std::f32::consts::FRAC_1_SQRT_2;
use std::iter::{once, successors};
use std::ops::Range;
use std::sync::Arc;

use cpui::{
    Color, CursorIcon, Font, FontSystem, Painter, Rect, Response, Side, Sizing, TextDirection, Ui,
};

use crate::attention::{
    ATTENTION_BAR_WIDTH, ATTENTION_HINT, ATTENTION_SEGMENTS, FLAG_BAND_WIDTH, FLAG_STRIPE,
    HunkScore,
};
use crate::button::{ButtonSize, show_button};
use crate::diff::{LineKind, LineRef, find_old_line};
use crate::highlight::Token;
use crate::review::line_menu::attach_line_menu;
use crate::review::panel::PanelItem;
use crate::review::selection::find_word_range;
use crate::review::title_strip::show_pill;
use crate::review::{Direction, EXPAND_STEP, ReviewView, get_hunk_key};
use crate::search::find_line_matches;
use crate::theme::{self, Palette};

const MARKER_WIDTH: f32 = 20.;
const NUMBER_WIDTH: f32 = 52.;
const SIGN_WIDTH: f32 = 20.;
const GUTTER_WIDTH: f32 = MARKER_WIDTH + 2. * NUMBER_WIDTH + SIGN_WIDTH;
const FOLDER_GUTTER_WIDTH: f32 = MARKER_WIDTH + NUMBER_WIDTH;
pub(super) const LINE_HEIGHT: f32 = 20.;
const NUMBER_RIGHT_PADDING: f32 = 8.;
const CODE_RIGHT_PADDING: f32 = 16.;
const UNDERLINE_GAP: f32 = 1.;
const GAP_TEXT_SIZE: f32 = 11.;
const GAP_ROW_MARGIN: f32 = 4.;
const GAP_ROW_PADDING: f32 = 2.;
const GAP_BUTTON_GAP: f32 = 4.;
const HIDDEN_LABEL_MARGIN: f32 = 12.;
const ORIGIN_PILL_MARGIN: f32 = 8.;
const MARKER_GAP: f32 = 2.;
const MARKER_DOT: f32 = 8.;
const PLUS_SIZE: f32 = 14.;
const PLUS_RADIUS: f32 = 3.;
const PLUS_TEXT_SIZE: f32 = 11.;
const FLAG_PILL_TOP: f32 = 2.;
const FLAG_PILL_RIGHT: f32 = 8.;
const FLAG_PILL_HEIGHT: f32 = 16.;
const FLAG_PILL_PADDING: f32 = 6.;
const FLAG_PILL_TEXT_SIZE: f32 = 11.;
const FLAG_PILL_LINE_HEIGHT: f32 = 14.;
const TOOLTIP_TEXT_SIZE: f32 = 12.;
const TOOLTIP_GAP: f32 = 6.;
const TOOLTIP_HINT_WIDTH: f32 = 240.;
const SEGMENT_GAP: f32 = 4.;
const SEGMENT_WIDTH: f32 = 16.;
const SEGMENT_HEIGHT: f32 = 4.;
const EMPTY_SEGMENT_ALPHA: f32 = 0.25;
const HINT_ALPHA: f32 = 0.7;

struct CodeText<'t> {
    text: &'t str,
    spans: &'t [(Range<usize>, Token)],
    marks: Vec<(Range<usize>, Color)>,
    underline: Option<Range<usize>>,
}

struct CodeLayout {
    rows: Vec<Range<usize>>,
    response: Response,
}

struct Markers {
    comment: Option<Response>,
    thread: Option<(usize, Response)>,
    plus: Option<Response>,
}

struct LineHits {
    gutter: Response,
    markers: Markers,
    code: CodeLayout,
    band: Option<Response>,
}

impl ReviewView {
    pub(super) fn get_gutter_width(&self) -> f32 {
        if self.review.folder {
            FOLDER_GUTTER_WIDTH
        } else {
            GUTTER_WIDTH
        }
    }

    fn list_gap_buttons(
        &self,
        file: usize,
        gap: usize,
    ) -> (u32, &'static [(&'static str, Direction)]) {
        let hidden = self
            .get_gap_lines(file, gap)
            .map_or(0, |lines| lines.count_hidden());
        let tail = gap == self.review.files[file].hunks.len();
        let buttons: &[(&str, Direction)] = match (hidden, gap, tail) {
            (0, _, _) => &[],
            (1..=EXPAND_STEP, _, true) => &[("↕", Direction::Down)],
            (1..=EXPAND_STEP, _, false) => &[("↕", Direction::Up)],
            (_, 0, _) => &[("↑", Direction::Up)],
            (_, _, true) => &[("↓", Direction::Down)],
            _ => &[("↓", Direction::Down), ("↑", Direction::Up)],
        };
        (hidden, buttons)
    }

    pub(super) fn track_command(&mut self, held: bool) {
        self.command_held = held;
    }

    fn track_hovered_word(&mut self, word: Option<(LineRef, Range<usize>)>) {
        self.hovered_word = word;
    }

    fn find_underlined_word(&self, anchor: LineRef) -> Option<Range<usize>> {
        self.hovered_word
            .as_ref()
            .filter(|(line, _)| self.command_held && *line == anchor)
            .map(|(_, range)| range.clone())
    }

    fn get_line_spans(&self, anchor: LineRef) -> &[(Range<usize>, Token)] {
        self.highlights
            .get(anchor.file)
            .and_then(Option::as_ref)
            .and_then(|file| file.get(anchor.hunk))
            .and_then(|hunk| hunk.get(anchor.line))
            .map_or(&[], Vec::as_slice)
    }

    fn build_line_marks(
        &self,
        anchor: LineRef,
        word_background: u32,
        palette: &Palette,
    ) -> Vec<(Range<usize>, Color)> {
        let line_matches = find_line_matches(&self.search.matches, anchor);
        let words = self
            .get_diff_line(anchor)
            .changes
            .iter()
            .map(|range| (range.clone(), theme::rgba(word_background)));
        let found = self.search.matches[line_matches.clone()]
            .iter()
            .zip(line_matches)
            .map(|(occurrence, index)| {
                let color = if index == self.search.current {
                    palette.search_current
                } else {
                    palette.search_match
                };
                (occurrence.range.clone(), theme::rgba(color))
            });
        let selection = self
            .find_selected_range(anchor)
            .filter(|range| !range.is_empty())
            .map(|range| (range, theme::rgba(palette.accent_subtle)));
        words.chain(found).chain(selection).collect()
    }

    fn is_attention_hovered(&self, key: (usize, usize)) -> bool {
        self.attention_hovered
            .and_then(|row| self.rows.get(row).copied())
            .and_then(get_hunk_key)
            == Some(key)
    }

    fn track_attention_hover(&mut self, ui: &mut Ui<'_>, row: usize, band: &Response) {
        let before = self.attention_hovered;
        self.hover_attention(row, band.hovered());
        if self.attention_hovered != before {
            ui.request_repaint();
        }
    }

    fn find_pointer_index(&self, ui: &Ui<'_>, anchor: LineRef, code: &CodeLayout) -> Option<usize> {
        let (x, y) = ui.pointer()?;
        let rect = code.response.rect();
        let text: &str = &self.get_diff_line(anchor).text;
        let row = code
            .rows
            .iter()
            .zip(successors(Some(rect.y), |top| Some(top + LINE_HEIGHT)))
            .take_while(|(_, top)| *top <= y)
            .last()
            .map_or_else(|| code.rows.first(), |(row, _)| Some(row))?;
        let font = get_code_font(ui);
        Some(
            row.start
                + ui.font_system().index_at(
                    font,
                    &text[row.clone()],
                    TextDirection::Ltr,
                    x - rect.x,
                ),
        )
    }

    fn handle_line_input(
        &mut self,
        ui: &mut Ui<'_>,
        anchor: LineRef,
        hits: &LineHits,
        line: &Response,
    ) {
        let LineHits {
            gutter,
            markers,
            code,
            ..
        } = hits;
        if markers.comment.is_some_and(|marker| marker.clicked()) {
            self.cancel_selection();
            self.reveal_card(PanelItem::Comment(anchor));
        }
        if let Some((thread, _)) = markers.thread.filter(|(_, marker)| marker.clicked()) {
            self.cancel_selection();
            self.reveal_card(PanelItem::Thread(thread));
        }
        let marker_hovered = markers
            .comment
            .into_iter()
            .chain(markers.thread.map(|(_, marker)| marker))
            .any(|marker| marker.hovered());
        let index = self.find_pointer_index(ui, anchor, code);
        let input = ui.input();
        let (pressed, released, down, command) =
            (input.pressed, input.released, input.down, input.command);
        let text_hovered = code.response.hovered();
        if pressed {
            if markers.plus.is_some_and(|plus| plus.hovered()) {
                self.start_selection(anchor, true);
            } else if gutter.hovered() && !marker_hovered {
                self.start_selection(anchor, false);
            } else if text_hovered && let Some(index) = index {
                ui.clear_focus();
                self.press_text(anchor, index, command);
            }
        }
        if let Some(index) = index.filter(|_| code.response.double_clicked()) {
            self.select_word(anchor, index);
        }
        if let Some(index) = index.filter(|_| down && line.hovered()) {
            self.drag_over_line(anchor, index);
        }
        if released && line.hovered() {
            self.finish_selection();
        }
        self.track_line_word(ui, anchor, index.filter(|_| text_hovered));
        if gutter.hovered() {
            ui.set_cursor(CursorIcon::Pointer);
        } else if text_hovered {
            ui.set_cursor(if self.find_underlined_word(anchor).is_some() {
                CursorIcon::Pointer
            } else {
                CursorIcon::Text
            });
        }
        if let Some(index) = index.filter(|_| code.response.secondary_clicked()) {
            self.select_word(anchor, index);
        }
        attach_line_menu(self, ui, gutter, anchor);
        attach_line_menu(self, ui, &code.response, anchor);
        attach_line_menu(self, ui, line, anchor);
    }

    fn press_text(&mut self, anchor: LineRef, index: usize, command: bool) {
        if !command {
            return self.start_text_selection(anchor, index);
        }
        let text = &self.get_diff_line(anchor).text;
        if let Some(query) = find_word_under(text, index).map(|range| text[range].to_string()) {
            self.open_search(Some(query));
        }
    }

    fn track_line_word(&mut self, ui: &mut Ui<'_>, anchor: LineRef, index: Option<usize>) {
        let word = match index {
            Some(index) => find_word_under(&self.get_diff_line(anchor).text, index)
                .map(|range| (anchor, range)),
            None if self
                .hovered_word
                .as_ref()
                .is_some_and(|(line, _)| *line == anchor) =>
            {
                None
            }
            None => return,
        };
        if self.hovered_word != word {
            self.track_hovered_word(word);
            if self.command_held {
                ui.request_repaint();
            }
        }
    }
}

pub(super) fn show_line(view: &mut ReviewView, ui: &mut Ui<'_>, row: usize, anchor: LineRef) {
    let palette = theme::get_palette(ui);
    let shown = &*view;
    let line = shown.get_diff_line(anchor);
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
    let flag = shown.attention_scores.lines.get(&anchor);
    let on_cursor = shown.cursor == Some(anchor);
    let selected = shown
        .find_selected_lines()
        .is_some_and(|lines| lines.contains(&anchor));
    let line_matches = find_line_matches(&shown.search.matches, anchor);
    let hovered = shown.is_row_hovered(row);
    let code = CodeText {
        text: &line.text,
        spans: shown.get_line_spans(anchor),
        marks: shown.build_line_marks(anchor, word_background, palette),
        underline: shown.find_underlined_word(anchor),
    };
    let tracked = shown.command_held;
    let (hits, response) =
        ui.row()
            .w_fill()
            .items_stretch()
            .bg(theme::rgba(if on_cursor || selected {
                palette.accent_subtle
            } else {
                background
            }))
            .mono()
            .text_size(theme::CODE_SIZE)
            .line_height(LINE_HEIGHT)
            .children_with_response(|ui| {
                ui.row().absolute().inset(0).bg(theme::rgba(
                    if hovered && !on_cursor && !selected {
                        palette.line_hover
                    } else {
                        theme::TRANSPARENT
                    },
                ));
                ui.row()
                    .absolute()
                    .inset(0)
                    .bg(theme::rgba(if line_matches.is_empty() {
                        theme::TRANSPARENT
                    } else if line_matches.contains(&shown.search.current) {
                        palette.search_line_current
                    } else {
                        palette.search_line
                    }));
                let (markers, gutter) = ui.row().items_stretch().children_with_response(|ui| {
                    let markers = show_markers(shown, ui, anchor, hovered, palette);
                    if !shown.review.folder {
                        show_number(ui, line.old, gutter_background, palette);
                    }
                    show_number(ui, line.new, gutter_background, palette);
                    if !shown.review.folder {
                        ui.row()
                            .w(SIGN_WIDTH)
                            .justify_center()
                            .items_start()
                            .text_color(theme::rgb(palette.text_faint))
                            .children(|ui| {
                                ui.text(sign);
                            });
                    }
                    markers
                });
                let code = show_code_text(ui, &code, palette, tracked);
                let band = show_attention_bar(shown, ui, anchor.file, anchor.hunk, palette);
                if let Some((reason, detail)) = flag {
                    show_flag_band(ui);
                    if hovered {
                        show_flag_reason(ui, reason, detail.as_ref(), palette);
                    }
                }
                LineHits {
                    gutter,
                    markers,
                    code,
                    band,
                }
            });
    if let Some(band) = &hits.band {
        view.track_attention_hover(ui, row, band);
    }
    view.handle_line_input(ui, anchor, &hits, &response);
}

pub(super) fn show_expanded_line(
    view: &ReviewView,
    ui: &mut Ui<'_>,
    file: usize,
    gap: usize,
    line: u32,
) {
    let palette = theme::get_palette(ui);
    let index = usize::try_from(line)
        .ok()
        .and_then(|line| line.checked_sub(1));
    let source = view.full_sources.get(file).and_then(Option::as_ref);
    let text = source
        .zip(index)
        .and_then(|(source, index)| source.lines.get(index))
        .map_or("", Arc::as_ref);
    let spans = source
        .and_then(|source| source.spans.as_deref())
        .zip(index)
        .and_then(|(spans, index)| spans.get(index))
        .map_or(&[][..], Vec::as_slice);
    let code = CodeText {
        text,
        spans,
        marks: Vec::new(),
        underline: None,
    };
    ui.row()
        .w_fill()
        .items_stretch()
        .mono()
        .text_size(theme::CODE_SIZE)
        .line_height(LINE_HEIGHT)
        .children(|ui| {
            ui.row().w(MARKER_WIDTH);
            show_number(
                ui,
                find_old_line(&view.review.files[file].hunks, gap, line),
                theme::TRANSPARENT,
                palette,
            );
            show_number(ui, Some(line), theme::TRANSPARENT, palette);
            ui.row().w(SIGN_WIDTH);
            show_code_text(ui, &code, palette, false);
        });
}

pub(super) fn show_gap_row(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    row: usize,
    file: usize,
    gap: usize,
) {
    let palette = theme::get_palette(ui);
    let (hidden, buttons) = view.list_gap_buttons(file, gap);
    let shown = &*view;
    let hunk = shown.review.files[file].hunks.get(gap);
    let (expanded, band) = ui
        .row()
        .w_fill()
        .items_center()
        .bg(theme::rgba(palette.hunk_line))
        .text_color(theme::rgb(palette.text_faint))
        .mono()
        .text_size(GAP_TEXT_SIZE)
        .line_height(LINE_HEIGHT)
        .mt(GAP_ROW_MARGIN)
        .py(GAP_ROW_PADDING)
        .children(|ui| {
            let expanded = ui
                .row()
                .w(GUTTER_WIDTH)
                .gap(GAP_BUTTON_GAP)
                .pl(MARKER_WIDTH)
                .children(|ui| {
                    buttons
                        .iter()
                        .filter_map(|&(glyph, direction)| {
                            show_button(ui, ButtonSize::Small, true, |ui| {
                                ui.text(glyph);
                            })
                            .clicked()
                            .then_some(direction)
                        })
                        .last()
                });
            if hidden > 0 {
                let label = if hidden == 1 { "line" } else { "lines" };
                ui.row().mr(HIDDEN_LABEL_MARGIN).children(|ui| {
                    ui.text(format_args!("{hidden} hidden {label}"));
                });
            }
            let band = hunk.and_then(|hunk| {
                let band = show_attention_bar(shown, ui, file, gap, palette);
                ui.text(&*hunk.header).truncate().w_fill();
                if let Some(origin) = shown.review.origins.get(&(file, gap)) {
                    ui.row().mr(ORIGIN_PILL_MARGIN).children(|ui| {
                        show_pill(ui, |ui| {
                            ui.text(&**origin)
                                .text_color(theme::rgb(palette.text_muted));
                        });
                    });
                }
                band
            });
            (expanded, band)
        });
    if let Some(direction) = expanded {
        view.expand_gap(file, gap, direction);
    }
    if let Some(band) = &band {
        view.track_attention_hover(ui, row, band);
    }
}

pub(super) fn show_flag_band(ui: &mut Ui<'_>) {
    let color = theme::rgb(theme::get_palette(ui).flag);
    ui.row()
        .absolute()
        .left(0)
        .top(0)
        .bottom(0)
        .w(FLAG_BAND_WIDTH)
        .children(|ui| {
            ui.canvas(Sizing::FILL, Sizing::FILL)
                .pointer_events_none()
                .paint(|painter| paint_stripes(painter, color));
        });
}

fn show_markers(
    view: &ReviewView,
    ui: &mut Ui<'_>,
    anchor: LineRef,
    hovered: bool,
    palette: &Palette,
) -> Markers {
    let has_comment = view.comments.contains_key(&anchor);
    let thread = view
        .threads
        .iter()
        .position(|placed| placed.anchor == Some(anchor));
    let accent = view.review.mode.get_mode_colors(palette).accent;
    ui.row()
        .w(MARKER_WIDTH)
        .center()
        .gap(MARKER_GAP)
        .children(|ui| {
            let comment = has_comment.then(|| {
                let (_, marker) = ui
                    .row()
                    .size(MARKER_DOT, MARKER_DOT)
                    .rounded_full()
                    .bg(theme::rgb(accent))
                    .children_with_response(|_| {});
                marker
            });
            let thread = thread.map(|thread| {
                let (_, marker) = ui
                    .row()
                    .size(MARKER_DOT, MARKER_DOT)
                    .rounded_full()
                    .border(1, theme::rgb(palette.github_mark))
                    .children_with_response(|_| {});
                (thread, marker)
            });
            let plus = (comment.is_none() && thread.is_none() && hovered).then(|| {
                let (_, plus) = ui
                    .row()
                    .size(PLUS_SIZE, PLUS_SIZE)
                    .rounded(PLUS_RADIUS)
                    .center()
                    .bg(theme::rgb(palette.button))
                    .text_size(PLUS_TEXT_SIZE)
                    .line_height(PLUS_SIZE)
                    .text_color(theme::rgb(palette.text_muted))
                    .children_with_response(|ui| {
                        ui.text("+");
                    });
                plus
            });
            Markers {
                comment,
                thread,
                plus,
            }
        })
}

fn show_number(ui: &mut Ui<'_>, number: Option<u32>, background: u32, palette: &Palette) {
    ui.row()
        .w(NUMBER_WIDTH)
        .pr(NUMBER_RIGHT_PADDING)
        .justify_end()
        .items_start()
        .when(number.is_some(), |cell| cell.bg(theme::rgba(background)))
        .text_color(theme::rgb(palette.text_faint))
        .children(|ui| {
            if let Some(number) = number {
                ui.text(number);
            }
        });
}

fn show_code_text(
    ui: &mut Ui<'_>,
    code: &CodeText<'_>,
    palette: &Palette,
    tracked: bool,
) -> CodeLayout {
    let font = get_code_font(ui);
    ui.column().w_fill().pr(CODE_RIGHT_PADDING).children(|ui| {
        let width = ui.available_width();
        let rows = wrap_code(ui.font_system(), font, code.text, width);
        let metrics = ui.font_system().metrics(font);
        let text_top = (LINE_HEIGHT - metrics.ascent - metrics.descent) / 2.;
        let underline_top = text_top + metrics.ascent + UNDERLINE_GAP;
        let canvas = ui.canvas(Sizing::FILL, LINE_HEIGHT * rows.len() as f32);
        let canvas = if tracked {
            canvas.track_pointer()
        } else {
            canvas
        };
        let response = canvas.paint(|painter| {
            paint_code(
                painter,
                code,
                &rows,
                font,
                (text_top, underline_top),
                palette,
            )
        });
        CodeLayout { rows, response }
    })
}

fn paint_code(
    painter: &mut Painter<'_>,
    code: &CodeText<'_>,
    rows: &[Range<usize>],
    font: Font,
    (text_top, underline_top): (f32, f32),
    palette: &Palette,
) {
    let ink = theme::rgb(palette.text);
    let segments = build_color_segments(code.spans, code.text.len());
    let tops = successors(Some(0.), |top| Some(top + LINE_HEIGHT));
    for (row, top) in rows.iter().zip(tops) {
        let line = &code.text[row.clone()];
        let measure =
            |painter: &Painter<'_>, at: usize| painter.measure(font, &line[..at - row.start]);
        for (range, color) in &code.marks {
            if let Some(range) = clip_range(range, row) {
                let left = measure(painter, range.start);
                let right = measure(painter, range.end);
                painter.rect(Rect::new(left, top, right - left, LINE_HEIGHT), *color);
            }
        }
        for (range, token) in &segments {
            if let Some(range) = clip_range(range, row) {
                let left = measure(painter, range.start);
                let color = token.map_or(ink, |token| theme::rgb(palette.get_token_color(token)));
                painter.text(font, (left, top + text_top), &code.text[range], color);
            }
        }
        if let Some(range) = code
            .underline
            .as_ref()
            .and_then(|range| clip_range(range, row))
        {
            let left = measure(painter, range.start);
            let right = measure(painter, range.end);
            painter.rect(Rect::new(left, top + underline_top, right - left, 1.), ink);
        }
    }
}

fn paint_stripes(painter: &mut Painter<'_>, color: Color) {
    let (width, height) = painter.size();
    let starts = successors(Some(-height), |start| Some(start + 2. * FLAG_STRIPE))
        .take_while(|start| *start < width);
    for start in starts {
        painter.line(
            (start, height),
            (start + height, 0.),
            FLAG_STRIPE * FRAC_1_SQRT_2,
            color,
        );
    }
}

fn show_attention_bar(
    view: &ReviewView,
    ui: &mut Ui<'_>,
    file: usize,
    hunk: usize,
    palette: &Palette,
) -> Option<Response> {
    let key = (file, hunk);
    let scored = *view.attention_scores.hunks.get(&key)?;
    let color = if view.is_attention_hovered(key) {
        theme::rgb(palette.text_muted)
    } else {
        theme::rgba(scored.level.to_rgba(palette.text_muted))
    };
    let (_, band) = ui
        .row()
        .absolute()
        .left(0)
        .top(0)
        .bottom(0)
        .w(ATTENTION_BAR_WIDTH)
        .bg(color)
        .children_with_response(|_| {});
    show_attention_tooltip(ui, &band, scored);
    Some(band)
}

fn show_attention_tooltip(ui: &mut Ui<'_>, band: &Response, scored: HunkScore) {
    let filled = scored.level.count_filled_segments();
    let label = scored.level.get_label();
    let percent = scored.get_percent();
    let ink = ui.theme().tooltip_foreground;
    ui.tooltip_with(band, format_args!("Attention: {label} · {percent}%"))
        .side(Side::Right)
        .children(|ui| {
            ui.column()
                .gap(TOOLTIP_GAP)
                .text_size(TOOLTIP_TEXT_SIZE)
                .children(|ui| {
                    ui.text(format_args!("Attention: {label} · {percent}%"))
                        .font_semibold();
                    ui.row().gap(SEGMENT_GAP).children(|ui| {
                        for segment in 0..ATTENTION_SEGMENTS {
                            ui.row()
                                .size(SEGMENT_WIDTH, SEGMENT_HEIGHT)
                                .rounded_full()
                                .bg(if segment < filled {
                                    ink
                                } else {
                                    ink.alpha(EMPTY_SEGMENT_ALPHA)
                                });
                        }
                    });
                    ui.column().w(TOOLTIP_HINT_WIDTH).children(|ui| {
                        ui.text(ATTENTION_HINT).text_color(ink.alpha(HINT_ALPHA));
                    });
                });
        });
}

fn show_flag_reason(ui: &mut Ui<'_>, reason: &str, detail: Option<&Arc<str>>, palette: &Palette) {
    let (_, pill) = ui
        .row()
        .absolute()
        .top(FLAG_PILL_TOP)
        .right(FLAG_PILL_RIGHT)
        .h(FLAG_PILL_HEIGHT)
        .px(FLAG_PILL_PADDING)
        .items_center()
        .rounded_full()
        .border(1, theme::rgb(palette.flag))
        .bg(theme::rgb(palette.card))
        .text_color(theme::rgb(palette.flag))
        .text_size(FLAG_PILL_TEXT_SIZE)
        .line_height(FLAG_PILL_LINE_HEIGHT)
        .font_semibold()
        .children_with_response(|ui| {
            ui.text(format_args!("⚠ {reason}"));
        });
    if let Some(detail) = detail {
        ui.tooltip(&pill, detail);
    }
}

fn get_code_font(ui: &Ui<'_>) -> Font {
    Font::mono(ui.theme().text_size(theme::CODE_SIZE))
}

fn wrap_code(fonts: &FontSystem, font: Font, text: &str, width: f32) -> Vec<Range<usize>> {
    let find_end = |start: usize| start + measure_row_length(fonts, font, &text[start..], width);
    successors(Some(0..find_end(0)), |row| {
        (row.end < text.len()).then(|| row.end..find_end(row.end))
    })
    .collect()
}

fn measure_row_length(fonts: &FontSystem, font: Font, rest: &str, width: f32) -> usize {
    if width <= 0. || fonts.measure(font, rest) <= width {
        return rest.len();
    }
    let nearest = fonts.index_at(font, rest, TextDirection::Ltr, width);
    let fitting = if fonts.caret_x(font, rest, TextDirection::Ltr, nearest) > width {
        rest[..nearest]
            .char_indices()
            .next_back()
            .map_or(0, |(index, _)| index)
    } else {
        nearest
    };
    let fitting = fitting.max(rest.chars().next().map_or(0, char::len_utf8));
    if rest[fitting..].starts_with(' ') {
        return fitting;
    }
    rest[..fitting]
        .rfind(' ')
        .map_or(fitting, |space| space + 1)
}

fn build_color_segments(
    spans: &[(Range<usize>, Token)],
    length: usize,
) -> Vec<(Range<usize>, Option<Token>)> {
    let covered = spans.last().map_or(0, |(range, _)| range.end);
    spans
        .iter()
        .scan(0, |cursor, (range, token)| {
            let gap = (*cursor < range.start).then_some((*cursor..range.start, None));
            *cursor = range.end;
            Some(gap.into_iter().chain(once((range.clone(), Some(*token)))))
        })
        .flatten()
        .chain((covered < length).then_some((covered..length, None)))
        .collect()
}

fn clip_range(range: &Range<usize>, row: &Range<usize>) -> Option<Range<usize>> {
    let start = range.start.max(row.start);
    let end = range.end.min(row.end);
    (start < end).then_some(start..end)
}

fn find_word_under(text: &str, index: usize) -> Option<Range<usize>> {
    find_word_range(text, index).filter(|range| range.contains(&index))
}
