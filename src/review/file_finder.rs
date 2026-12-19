use std::cmp::Reverse;
use std::ops::Range;

use cpui::Ui;
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use crate::diff::FileDiff;
use crate::review::{FocusTarget, ReviewView};

const CARD_WIDTH: f32 = 560.;
const LIST_MAX_HEIGHT: f32 = 360.;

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
    }

    fn step_file_selection(&mut self, forward: bool) {
        let last = self.file_finder.matches.len().saturating_sub(1);
        self.file_finder.selected = if forward {
            (self.file_finder.selected + 1).min(last)
        } else {
            self.file_finder.selected.saturating_sub(1)
        };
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
    if view.file_finder.visible {
        ui.text_input(&mut view.file_finder.query)
            .placeholder("Search files");
    }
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
