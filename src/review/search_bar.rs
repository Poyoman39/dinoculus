use std::collections::{BTreeSet, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use cpui::{Color, CursorIcon, IconName, Key, Response, Ui};

use crate::diff::LineRef;
use crate::review::{DiffScroll, FocusTarget, ReviewView, Row, RowScroll, get_line_anchor, is_due};
use crate::search::{SearchMatch, SearchOption, find_matches};
use crate::theme::{self, Palette};

const MARK_BUCKETS: f32 = 1000.;
const COUNTER_WIDTH: f32 = 80.;
const BAR_GAP: f32 = 4.;
const BAR_PADDING_X: f32 = 8.;
const BAR_PADDING_Y: f32 = 6.;
const FIELD_PADDING_RIGHT: f32 = 4.;
const TOGGLE_GAP: f32 = 2.;
const TOGGLE_HEIGHT: f32 = 20.;
const TOGGLE_PADDING: f32 = 4.;
const TOGGLE_RADIUS: f32 = 4.;
const BAR_TEXT_SIZE: f32 = 12.;
const DIVIDER_MARGIN: f32 = 4.;
const DIVIDER_HEIGHT: f32 = 16.;
const REFRESH_DELAY: Duration = Duration::from_millis(150);
const OPTION_LABELS: [(SearchOption, &str); 3] = [
    (SearchOption::CaseSensitive, "Aa"),
    (SearchOption::WholeWord, "wd"),
    (SearchOption::Regex, ".*"),
];

type SearchMarks = (Rc<[f32]>, Vec<Range<f32>>);

#[derive(Default)]
pub(super) struct SearchBar {
    pub(super) query: String,
    pub(super) visible: bool,
    options: HashSet<SearchOption>,
    pub(super) matches: Vec<SearchMatch>,
    invalid: bool,
    pub(super) current: usize,
    marks: Option<SearchMarks>,
    pub(super) filtering: bool,
    full_list: Option<(Vec<Row>, DiffScroll)>,
    refresh_at: Option<Instant>,
    input_focused: bool,
}

impl ReviewView {
    pub(super) fn open_search(&mut self, query: Option<String>) {
        self.search.visible = true;
        if let Some(query) = query.filter(|text| !text.contains('\n')) {
            self.search.query = query;
        }
        self.focus_request = Some(FocusTarget::Search);
        self.refresh_search();
    }

    pub(super) fn select_next_match(&mut self) {
        self.step_match(true);
    }

    pub(super) fn select_previous_match(&mut self) {
        self.step_match(false);
    }

    pub(super) fn toggle_search_option(&mut self, option: SearchOption) {
        if !self.search.options.remove(&option) {
            self.search.options.insert(option);
        }
        self.refresh_search();
    }

    pub(super) fn update_search_matches(&mut self) {
        if !self.search.visible {
            return;
        }
        let first_line = self
            .rows
            .iter()
            .skip(self.diff_scroll.top)
            .find_map(get_line_anchor);
        let filtering = !self.search.query.is_empty();
        if filtering && !self.search.filtering {
            self.search.full_list = Some((
                std::mem::take(&mut self.rows),
                std::mem::take(&mut self.diff_scroll),
            ));
        }
        self.search.filtering = filtering;
        let results = find_matches(&self.review.files, &self.search.query, &self.search.options);
        self.search.invalid = results.is_err();
        self.search.matches = results.unwrap_or_default();
        self.search.marks = None;
        self.search.current = first_line
            .map(|anchor| {
                self.search
                    .matches
                    .partition_point(|occurrence| occurrence.anchor < anchor)
            })
            .filter(|index| *index < self.search.matches.len())
            .unwrap_or(0);
    }

    pub(super) fn close_search(&mut self) {
        let current = self.get_current_anchor();
        self.search.visible = false;
        self.search.matches = Vec::new();
        self.search.marks = None;
        self.search.invalid = false;
        self.search.refresh_at = None;
        if std::mem::take(&mut self.search.filtering) {
            self.stop_filtering(current);
        }
    }

    pub(super) fn schedule_refresh(&mut self) {
        self.search.refresh_at = Some(Instant::now() + REFRESH_DELAY);
    }

    pub(super) fn tick_search(&mut self, ui: &mut Ui<'_>) {
        if self.search.refresh_at.is_some_and(|at| is_due(ui, at)) {
            self.search.refresh_at = None;
            self.refresh_search();
        }
    }

    fn refresh_search(&mut self) {
        let was_filtering = self.search.filtering;
        let current = self.get_current_anchor();
        self.update_search_matches();
        match (was_filtering, self.search.filtering) {
            (true, false) => self.stop_filtering(current),
            (false, false) => {}
            _ => self.sync_rows(),
        }
        self.reveal_current_match();
    }

    fn stop_filtering(&mut self, current: Option<LineRef>) {
        if let Some((rows, scroll)) = self.search.full_list.take() {
            self.diff_scroll = DiffScroll {
                request: Some(RowScroll::Top(scroll.top, scroll.top_offset)),
                ..scroll
            };
            self.replace_rows(rows);
        }
        let rows = self.build_rows();
        if rows != self.rows {
            self.replace_rows(rows);
        }
        if let Some(anchor) = current {
            self.scroll_to_line(anchor);
        }
    }

    pub(super) fn discard_full_list(&mut self) {
        if let Some((rows, scroll)) = self.search.full_list.as_mut() {
            rows.clear();
            *scroll = DiffScroll::default();
        }
    }

    fn get_current_anchor(&self) -> Option<LineRef> {
        self.search
            .matches
            .get(self.search.current)
            .map(|occurrence| occurrence.anchor)
    }

    fn step_match(&mut self, forward: bool) {
        let count = self.search.matches.len();
        if count == 0 {
            return;
        }
        self.search.current = if forward {
            (self.search.current + 1) % count
        } else {
            (self.search.current + count - 1) % count
        };
        self.reveal_current_match();
    }

    fn reveal_current_match(&mut self) {
        if let Some(anchor) = self.get_current_anchor() {
            self.scroll_to_line(anchor);
        }
    }

    pub(super) fn build_search_marks(&self, palette: &Palette) -> Vec<(Range<f32>, u32)> {
        if self.search.matches.is_empty() {
            return Vec::new();
        }
        let current_row = self
            .search
            .matches
            .get(self.search.current)
            .and_then(|found| self.find_match_row(found));
        let others: Vec<Range<f32>> = self.search.marks.as_ref().map_or_else(
            || {
                let other_rows: BTreeSet<usize> = self
                    .search
                    .matches
                    .iter()
                    .filter_map(|found| self.find_match_row(found))
                    .filter(|row| Some(*row) != current_row)
                    .collect();
                other_rows
                    .into_iter()
                    .map(|row| self.get_row_span(row))
                    .collect()
            },
            |(_, spans)| spans.clone(),
        );
        others
            .into_iter()
            .map(|span| (span, palette.search_match))
            .chain(current_row.map(|row| (self.get_row_span(row), palette.search_current)))
            .collect()
    }

    pub(super) fn cache_search_marks(&mut self) {
        let tops = self.row_tops.clone();
        if self
            .search
            .marks
            .as_ref()
            .is_some_and(|(cached, _)| Rc::ptr_eq(cached, &tops))
        {
            return;
        }
        let buckets: BTreeSet<usize> = self
            .search
            .matches
            .chunk_by(|previous, next| previous.anchor == next.anchor)
            .filter_map(|line| self.find_match_row(&line[0]))
            .map(|row| (self.get_row_span(row).start * MARK_BUCKETS) as usize)
            .collect();
        let spans = buckets
            .into_iter()
            .map(|bucket| bucket as f32 / MARK_BUCKETS..(bucket + 1) as f32 / MARK_BUCKETS)
            .collect();
        self.search.marks = Some((tops, spans));
    }

    fn find_match_row(&self, found: &SearchMatch) -> Option<usize> {
        self.find_row(Row::Line(found.anchor))
            .or_else(|| self.find_row(Row::File(found.anchor.file)))
    }
}

pub(super) fn show(view: &mut ReviewView, ui: &mut Ui<'_>) {
    if view.search.input_focused && ui.take_key(Key::Escape) {
        view.search.input_focused = false;
        return view.close_search();
    }
    let palette = theme::get_palette(ui);
    let counter = describe_counter(view, palette);
    ui.column().w_fill().children(|ui| {
        ui.row()
            .w_fill()
            .items_center()
            .gap(BAR_GAP)
            .px(BAR_PADDING_X)
            .py(BAR_PADDING_Y)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .pr(FIELD_PADDING_RIGHT)
                    .rounded_md()
                    .border(1, theme::rgb(palette.border))
                    .children(|ui| show_search_field(view, ui, palette));
                ui.row()
                    .mx(DIVIDER_MARGIN)
                    .size(1, DIVIDER_HEIGHT)
                    .bg(theme::rgb(palette.border));
                if show_bar_button(ui, "Previous match", IconName::ChevronLeft).clicked() {
                    view.select_previous_match();
                    view.focus_request = Some(FocusTarget::Search);
                }
                if show_bar_button(ui, "Next match", IconName::ChevronRight).clicked() {
                    view.select_next_match();
                    view.focus_request = Some(FocusTarget::Search);
                }
                ui.row()
                    .w(COUNTER_WIDTH)
                    .px(TOGGLE_PADDING)
                    .text_size(BAR_TEXT_SIZE)
                    .children(|ui| {
                        if let Some((text, color)) = counter {
                            ui.text(text).text_color(color);
                        }
                    });
                if show_bar_button(ui, "Close search", IconName::Close).clicked() {
                    view.close_search();
                }
            });
        ui.row().w_fill().h(1).bg(theme::rgb(palette.border_muted));
    });
}

fn show_search_field(view: &mut ReviewView, ui: &mut Ui<'_>, palette: &Palette) {
    let input = ui
        .text_input(&mut view.search.query)
        .placeholder("Search")
        .unframed()
        .response();
    if view.focus_request == Some(FocusTarget::Search) {
        ui.focus(&input);
        view.focus_request = None;
    }
    view.search.input_focused = input.focused();
    if input.changed() {
        view.schedule_refresh();
    }
    if input.submitted() {
        if ui.input().shift {
            view.select_previous_match();
        } else {
            view.select_next_match();
        }
    }
    ui.row().gap(TOGGLE_GAP).children(|ui| {
        for (option, label) in OPTION_LABELS {
            let enabled = view.search.options.contains(&option);
            let (_, toggle) = ui
                .row()
                .h(TOGGLE_HEIGHT)
                .px(TOGGLE_PADDING)
                .items_center()
                .rounded(TOGGLE_RADIUS)
                .mono()
                .text_size(BAR_TEXT_SIZE)
                .text_color(theme::rgb(if enabled {
                    palette.accent
                } else {
                    palette.text_muted
                }))
                .when(enabled, |toggle| {
                    toggle.bg(theme::rgba(palette.accent_subtle))
                })
                .hover(|style| style.bg(theme::rgb(palette.hover)))
                .children_with_response(|ui| {
                    ui.rich_text::<()>(|text| {
                        let run = text.text(label);
                        if option == SearchOption::WholeWord {
                            run.underline();
                        }
                    });
                });
            if toggle.hovered() {
                ui.set_cursor(CursorIcon::Pointer);
            }
            if toggle.clicked() {
                view.toggle_search_option(option);
                view.focus_request = Some(FocusTarget::Search);
            }
        }
    });
}

fn show_bar_button(ui: &mut Ui<'_>, label: &str, icon: IconName) -> Response {
    ui.button(label)
        .icon(icon)
        .icon_only()
        .ghost()
        .small()
        .tooltip(label)
        .response()
}

fn describe_counter(view: &ReviewView, palette: &Palette) -> Option<(String, Color)> {
    let count = view.search.matches.len();
    if view.search.invalid {
        Some((
            "Invalid regex".to_string(),
            theme::rgb(palette.removed_text),
        ))
    } else if count > 0 {
        Some((
            format!("{}/{count}", view.search.current + 1),
            theme::rgb(palette.text_muted),
        ))
    } else if view.search.query.is_empty() {
        None
    } else {
        Some(("No results".to_string(), theme::rgb(palette.text_muted)))
    }
}
