use std::cmp::Reverse;
use std::ops::Range;

use cpui::{CursorIcon, Key, Place, Style, Ui};
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use crate::diff::FileDiff;
use crate::file_icons::show_file_icon;
use crate::review::title_strip::get_title_strip_height;
use crate::review::{FocusTarget, ReviewView};
use crate::theme::{self, Palette, rgb};

const CARD_WIDTH: f32 = 560.;
const CARD_OFFSET: f32 = 4.;
const LIST_MAX_HEIGHT: f32 = 360.;
const ROW_HEIGHT: f32 = 24.;
const ROW_RADIUS: f32 = 6.;

struct FileMatch {
    file: usize,
    score: u32,
    indices: Vec<u32>,
}

#[derive(Default)]
pub(super) struct FileFinder {
    query: String,
    visible: bool,
    matches: Vec<FileMatch>,
    selected: usize,
    reveal_selected: bool,
}

impl ReviewView {
    pub(super) fn toggle_file_finder(&mut self) {
        if self.file_finder.visible {
            self.close_file_finder();
            return;
        }
        self.file_finder.visible = true;
        self.file_finder.query.clear();
        self.focus_request = Some(FocusTarget::FileFinder);
        self.refresh_file_matches();
    }

    fn close_file_finder(&mut self) {
        self.file_finder.visible = false;
    }

    fn refresh_file_matches(&mut self) {
        if !self.file_finder.visible {
            return;
        }
        self.file_finder.matches = find_file_matches(&self.review.files, &self.file_finder.query);
        self.file_finder.selected = 0;
        self.file_finder.reveal_selected = true;
    }

    fn step_file_selection(&mut self, forward: bool) {
        let last = self.file_finder.matches.len().saturating_sub(1);
        self.file_finder.selected = if forward {
            (self.file_finder.selected + 1).min(last)
        } else {
            self.file_finder.selected.saturating_sub(1)
        };
        self.file_finder.reveal_selected = true;
    }

    fn open_selected_file(&mut self) {
        if let Some(file) = self
            .file_finder
            .matches
            .get(self.file_finder.selected)
            .map(|found| found.file)
        {
            self.open_found_file(file);
        }
    }

    fn open_found_file(&mut self, file: usize) {
        self.close_file_finder();
        self.reveal_file(file);
    }
}

pub(super) fn show(view: &mut ReviewView, ui: &mut Ui<'_>) {
    if !view.file_finder.visible {
        return;
    }
    let palette = theme::get_palette(ui);
    let (_, backdrop) = ui
        .overlay(Place::Fill)
        .items_center()
        .pt(get_title_strip_height() + CARD_OFFSET)
        .children_with_response(|ui| {
            ui.column()
                .w(CARD_WIDTH)
                .rounded(theme::CARD_RADIUS)
                .border(1, rgb(palette.border))
                .bg(rgb(palette.card))
                .overflow_hidden()
                .children_with_response(|ui| show_card(view, ui, palette));
        });
    if backdrop.clicked() {
        view.close_file_finder();
    }
}

fn show_card(view: &mut ReviewView, ui: &mut Ui<'_>, palette: &Palette) {
    if ui.take_key(Key::Escape) {
        view.close_file_finder();
    }
    if ui.take_key(Key::Up) {
        view.step_file_selection(false);
    }
    if ui.take_key(Key::Down) {
        view.step_file_selection(true);
    }
    ui.column().w_fill().p(4).children(|ui| {
        let input = ui
            .text_input(&mut view.file_finder.query)
            .placeholder("Search files")
            .response();
        if view.focus_request == Some(FocusTarget::FileFinder) {
            ui.focus(&input);
            view.focus_request = None;
        }
        if input.changed() {
            view.refresh_file_matches();
        }
        if input.submitted() {
            view.open_selected_file();
        }
    });
    ui.row()
        .w_fill()
        .h(1)
        .bg(rgb(palette.border_muted))
        .children(|_| {});
    if view.file_finder.matches.is_empty() {
        ui.row().px(12).py(8).children(|ui| {
            ui.text("No matching files")
                .text_color(rgb(palette.text_muted));
        });
        return;
    }
    let mut picked = None;
    let style = Style::column().w_fill().max_h(LIST_MAX_HEIGHT).p(2);
    let list = ui
        .list(view.file_finder.matches.len())
        .row_height(ROW_HEIGHT)
        .style(style)
        .row_key(|index| view.file_finder.matches[index].file)
        .show(|ui, index| {
            let found = &view.file_finder.matches[index];
            let selected = index == view.file_finder.selected;
            let path = &view.review.files[found.file].path;
            if show_match_row(ui, path, &found.indices, selected, palette) {
                picked = Some(found.file);
            }
        });
    if std::mem::take(&mut view.file_finder.reveal_selected) {
        ui.scroll_to_row(&list, view.file_finder.selected);
    }
    if let Some(file) = picked {
        view.open_found_file(file);
    }
}

fn show_match_row(
    ui: &mut Ui<'_>,
    path: &str,
    indices: &[u32],
    selected: bool,
    palette: &Palette,
) -> bool {
    let highlights = build_highlights(path, indices);
    let accent = rgb(palette.accent);
    let (_, row) = ui
        .row()
        .w_fill()
        .h_fill()
        .px(8)
        .gap(6)
        .rounded(ROW_RADIUS)
        .when(selected, |row| row.bg(rgb(palette.pill_selected)))
        .when(!selected, |row| {
            row.hover(|style| style.bg(rgb(palette.pill_hover)))
        })
        .children_with_response(|ui| {
            show_file_icon(ui, path);
            ui.rich_text::<()>(|text| {
                let end = highlights.iter().fold(0, |end, range| {
                    if range.start > end {
                        text.text(&path[end..range.start]);
                    }
                    text.text(&path[range.clone()]).text_color(accent);
                    range.end
                });
                text.text(&path[end..]);
            })
            .truncate();
        });
    if row.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    row.clicked()
}

fn find_file_matches(files: &[FileDiff], query: &str) -> Vec<FileMatch> {
    let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    let mut matches: Vec<FileMatch> = files
        .iter()
        .enumerate()
        .filter_map(|(file, diff)| {
            let chars: Vec<char> = if diff.path.is_ascii() {
                Vec::new()
            } else {
                diff.path.chars().collect()
            };
            let haystack = if diff.path.is_ascii() {
                Utf32Str::Ascii(diff.path.as_bytes())
            } else {
                Utf32Str::Unicode(&chars)
            };
            let mut indices = Vec::new();
            let score = pattern.indices(haystack, &mut matcher, &mut indices)?;
            indices.sort_unstable();
            indices.dedup();
            Some(FileMatch {
                file,
                score,
                indices,
            })
        })
        .collect();
    matches.sort_by_key(|found| Reverse(found.score));
    matches
}

fn build_highlights(path: &str, indices: &[u32]) -> Vec<Range<usize>> {
    path.char_indices()
        .enumerate()
        .filter(|(index, _)| {
            u32::try_from(*index).is_ok_and(|index| indices.binary_search(&index).is_ok())
        })
        .map(|(_, (start, character))| start..start + character.len_utf8())
        .collect()
}
