use std::cmp::Ordering;

use cpui::{Font, Response, Ui};

use crate::attention::AttentionScores;
use crate::file_icons::{SORT_ICON, get_own_bitmap};
use crate::review::ReviewView;
use crate::review::path_label::{Ellipsis, show_path_label};
use crate::settings::{SortMode, get_settings};
use crate::theme::{self, rgb};
use crate::tree::{TreeEntry, TreeRow};

pub(super) type Choice = (&'static str, bool, bool);

const SORT_ICON_SIZE: f32 = 14.;
const FOLDER_TEXT_SIZE: f32 = 12.;
const LABEL_GAP: f32 = 6.;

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
    let palette = theme::get_palette(ui);
    let icon = get_own_bitmap(ui, SORT_ICON, SORT_ICON_SIZE, palette.text_muted);
    let button = ui
        .button("Sort files")
        .ghost()
        .small()
        .when_some(icon.as_ref(), |button, icon| button.icon(icon).icon_only())
        .tooltip("Sort files")
        .response();
    if let Some(choice) = show_choice_menu(ui, &button, view.list_sort_choices()) {
        pick_sort_choice(view, choice);
    }
}

pub(super) fn show_choice_menu<const N: usize>(
    ui: &mut Ui<'_>,
    trigger: &Response,
    choices: [Choice; N],
) -> Option<usize> {
    ui.dropdown_menu(trigger)
        .children(|ui| {
            choices.into_iter().enumerate().fold(
                None,
                |picked, (index, (label, checked, enabled))| {
                    let clicked = ui
                        .menu_item(label)
                        .checked(checked)
                        .disabled(!enabled)
                        .clicked();
                    clicked.then_some(index).or(picked)
                },
            )
        })
        .flatten()
}

pub(super) fn show_file_label(view: &mut ReviewView, ui: &mut Ui<'_>, name: &str, file: usize) {
    let name_font = Font::ui(theme::BODY_SIZE);
    if !view.is_attention_sorted() {
        show_path_label(ui, name, Ellipsis::End, name_font, None);
        return;
    }
    let palette = theme::get_palette(ui);
    let folder = get_folder_path(&view.review.files[file].path);
    ui.row()
        .w_fill()
        .overflow_hidden()
        .gap(LABEL_GAP)
        .children(|ui| {
            let measured = Font::ui(ui.theme().text_size(theme::BODY_SIZE));
            let name_width = ui.font_system().measure(measured, name).ceil();
            let available = ui.available_width();
            ui.row()
                .w(name_width.min(available))
                .children(|ui| show_path_label(ui, name, Ellipsis::End, name_font, None));
            ui.row()
                .w_fill()
                .text_color(rgb(palette.text_muted))
                .children(|ui| {
                    show_path_label(
                        ui,
                        &folder,
                        Ellipsis::Start,
                        Font::ui(FOLDER_TEXT_SIZE),
                        None,
                    )
                });
        });
}

fn get_file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

pub(super) fn get_folder_path(path: &str) -> String {
    path.rsplit_once('/')
        .map_or_else(String::new, |(folder, _)| folder.to_string())
}
