use std::cmp::Ordering;

use cpui::Ui;

use crate::attention::AttentionScores;
use crate::review::ReviewView;
use crate::settings::{SortMode, get_settings};
use crate::tree::{TreeEntry, TreeRow};

pub(super) type Choice = (&'static str, bool, bool);

pub(super) type PickChoice = fn(&mut ReviewView, usize);

pub(super) const SORT_MODES: [SortMode; 3] =
    [SortMode::Default, SortMode::Attention, SortMode::Guided];

#[derive(Clone, Copy, Default)]
pub(super) struct AttentionSort {
    mode: SortMode,
}

impl AttentionSort {
    pub(super) fn follow_new_scores(self, scores: &AttentionScores) -> Self {
        let default_sort = get_settings().default_sort;
        Self {
            mode: if self.mode == SortMode::Default && is_sort_available(default_sort, scores) {
                default_sort
            } else {
                self.mode
            },
        }
    }
}

pub(super) fn get_sort_label(mode: SortMode) -> &'static str {
    match mode {
        SortMode::Default => "Default order",
        SortMode::Attention => "Attention",
        SortMode::Guided => "Guided",
    }
}

pub(super) fn list_default_sort_choices(selected: SortMode) -> [Choice; 3] {
    SORT_MODES.map(|mode| (get_sort_label(mode), mode == selected, true))
}

fn is_sort_available(mode: SortMode, scores: &AttentionScores) -> bool {
    match mode {
        SortMode::Default => true,
        SortMode::Attention => !scores.is_empty(),
        SortMode::Guided => !scores.sections.is_empty(),
    }
}

impl ReviewView {
    pub(super) fn toggle_attention_sort(&mut self) {
        let mode = if self.is_attention_sorted() {
            SortMode::Default
        } else {
            SortMode::Attention
        };
        self.set_sort_mode(mode);
    }

    fn set_sort_mode(&mut self, mode: SortMode) {
        if !is_sort_available(mode, &self.attention_scores) {
            return;
        }
        self.attention_sort = AttentionSort { mode };
        self.guided_open_sections.clear();
        self.guided_closed_sections.clear();
        self.apply_file_order();
    }

    pub(crate) fn apply_file_order(&mut self) {
        self.refresh_tree_rows();
        self.reset_rows();
    }

    pub(crate) fn is_attention_sorted(&self) -> bool {
        self.attention_sort.mode == SortMode::Attention && !self.attention_scores.is_empty()
    }

    pub(super) fn is_guided(&self) -> bool {
        self.attention_sort.mode == SortMode::Guided && !self.attention_scores.sections.is_empty()
    }

    pub(super) fn list_file_order(&self) -> Vec<usize> {
        if let Some(order) = self.list_guided_order() {
            return order;
        }
        let files = 0..self.review.files.len();
        if !self.is_attention_sorted() {
            return files.collect();
        }
        let keys: Vec<(bool, Option<f32>)> = files
            .clone()
            .map(|file| (self.has_flagged_lines(file), self.get_max_hunk_score(file)))
            .collect();
        let mut order: Vec<usize> = files.collect();
        order.sort_by(|a, b| keys[*b].partial_cmp(&keys[*a]).unwrap_or(Ordering::Equal));
        order
    }

    pub(super) fn get_max_hunk_score(&self, file: usize) -> Option<f32> {
        self.attention_scores
            .hunks
            .iter()
            .filter(|((scored_file, _), _)| *scored_file == file)
            .map(|(_, scored)| scored.score)
            .reduce(f32::max)
    }

    pub(super) fn build_sorted_tree_rows(&self) -> Vec<TreeRow> {
        self.list_file_order()
            .into_iter()
            .map(|file| TreeRow {
                depth: 0,
                entry: TreeEntry::File {
                    name: get_file_name(&self.review.files[file].path)
                        .to_string()
                        .into(),
                    file,
                },
            })
            .collect()
    }

    pub(super) fn list_sort_choices(&self) -> [Choice; 3] {
        let shown = if self.is_guided() {
            SortMode::Guided
        } else if self.is_attention_sorted() {
            SortMode::Attention
        } else {
            SortMode::Default
        };
        SORT_MODES.map(|mode| {
            (
                get_sort_label(mode),
                mode == shown,
                is_sort_available(mode, &self.attention_scores),
            )
        })
    }
}

pub(super) fn pick_sort_choice(view: &mut ReviewView, choice: usize) {
    if let Some(mode) = SORT_MODES.get(choice) {
        view.set_sort_mode(*mode)
    }
}

pub(super) fn show_sort_button(view: &mut ReviewView, ui: &mut Ui<'_>) {
    if ui.button("Sort").ghost().small().clicked() {
        view.toggle_attention_sort();
    }
}

pub(super) fn show_file_label(view: &mut ReviewView, ui: &mut Ui<'_>, name: &str, file: usize) {
    ui.text(name).truncate();
    if view.is_attention_sorted() {
        ui.text(get_folder_path(&view.review.files[file].path))
            .truncate();
    }
}

fn get_file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

pub(super) fn get_folder_path(path: &str) -> String {
    path.rsplit_once('/')
        .map_or_else(String::new, |(folder, _)| folder.to_string())
}
