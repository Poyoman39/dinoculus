use std::cmp::Ordering;

#[cfg(not(target_os = "macos"))]
use gpui::Entity;
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, div, px, rgb};
#[cfg(target_os = "macos")]
use gpui::{Window, prelude::*};
use gpui_component::Icon;
#[cfg(not(target_os = "macos"))]
use gpui_component::Sizable;
#[cfg(not(target_os = "macos"))]
use gpui_component::button::{Button, ButtonVariants};
#[cfg(not(target_os = "macos"))]
use gpui_component::menu::{DropdownMenu, PopupMenu};

use crate::attention::AttentionScores;
use crate::file_icons::SORT_ICON;
use crate::review::ReviewView;
#[cfg(not(target_os = "macos"))]
use crate::review::line_menu::build_menu_item;
use crate::review::path_label::render_path_label;
use crate::review::tree_card::render_diff_stat;
use crate::settings::{SortMode, get_settings};
use crate::theme::{self, Palette};
use crate::tree::{TreeEntry, TreeRow};

pub(super) type Choice = (&'static str, bool, bool);

pub(super) type PickChoice = fn(&mut ReviewView, usize, &mut Context<ReviewView>);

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
    pub(super) fn toggle_attention_sort(&mut self, cx: &mut Context<Self>) {
        let mode = if self.is_attention_sorted() {
            SortMode::Default
        } else {
            SortMode::Attention
        };
        self.set_sort_mode(mode, cx);
    }

    fn set_sort_mode(&mut self, mode: SortMode, cx: &mut Context<Self>) {
        if !is_sort_available(mode, &self.attention_scores) {
            return;
        }
        self.attention_sort = AttentionSort { mode };
        self.guided_section = None;
        self.apply_file_order();
        cx.notify();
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

    pub(super) fn render_file_label(
        &self,
        name: &SharedString,
        file: usize,
        palette: &Palette,
    ) -> AnyElement {
        let label = div().flex_1().min_w_0().pl_1p5();
        if !self.is_attention_sorted() {
            return label.truncate().child(name.clone()).into_any_element();
        }
        label
            .flex()
            .items_center()
            .gap_1p5()
            .overflow_hidden()
            .child(div().min_w_0().truncate().child(name.clone()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(px(12.))
                    .text_color(rgb(palette.text_muted))
                    .child(render_path_label(
                        get_folder_path(&self.review.files[file].path).into(),
                    )),
            )
            .into_any_element()
    }

    fn list_sort_choices(&self) -> [Choice; 3] {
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

    pub(super) fn render_tree_toolbar(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .pt_1()
            .pr(px(theme::GAP))
            .children(self.render_diff_sum(palette))
            .child(self.render_sort_button(palette, cx))
    }

    fn render_diff_sum(&self, palette: &Palette) -> Option<impl IntoElement> {
        (!self.review.folder).then(|| {
            let (added, removed) = self
                .review
                .files
                .iter()
                .filter(|file| !file.binary)
                .fold((0, 0), |(added, removed), file| {
                    (added + file.added, removed + file.removed)
                });
            div()
                .flex()
                .gap_1()
                .pl(px(7.))
                .text_size(px(11.))
                .children(render_diff_stat(added, removed, palette))
        })
    }
}

#[cfg(target_os = "macos")]
impl ReviewView {
    fn render_sort_button(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("sort-button")
            .flex_none()
            .ml_auto()
            .mr(px(3.))
            .p_1()
            .rounded_md()
            .cursor_pointer()
            .text_color(rgb(palette.text_muted))
            .hover(|style| style.bg(rgb(palette.hover)))
            .on_click(cx.listener(|view, _, window, cx| {
                open_choice_menu(view.list_sort_choices(), pick_sort_choice, window, cx)
            }))
            .child(Icon::empty().path(SORT_ICON).size(px(14.)))
            .into_any_element()
    }
}

#[cfg(not(target_os = "macos"))]
impl ReviewView {
    fn render_sort_button(&self, _: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        Button::new("sort-button")
            .ml_auto()
            .ghost()
            .small()
            .icon(Icon::empty().path(SORT_ICON))
            .dropdown_menu(move |menu, _, cx| {
                let choices = view.read(cx).list_sort_choices();
                build_choice_menu(menu, &view, choices, pick_sort_choice)
            })
            .into_any_element()
    }
}

#[cfg(target_os = "macos")]
pub(super) fn open_choice_menu<const N: usize>(
    choices: [Choice; N],
    pick: PickChoice,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) {
    cx.spawn_in(window, async move |view, cx| {
        if let Some(choice) = crate::native_menu::show_choice_menu(
            choices
                .into_iter()
                .map(|(label, checked, enabled)| (label.to_string(), checked, enabled)),
        ) {
            view.update(cx, |view, cx| pick(view, choice, cx)).ok();
        }
    })
    .detach();
}

#[cfg(not(target_os = "macos"))]
pub(super) fn build_choice_menu<const N: usize>(
    menu: PopupMenu,
    view: &Entity<ReviewView>,
    choices: [Choice; N],
    pick: PickChoice,
) -> PopupMenu {
    choices
        .into_iter()
        .enumerate()
        .fold(menu, |menu, (index, (label, checked, enabled))| {
            menu.item(
                build_menu_item(label, view.clone(), move |view, _, cx| {
                    pick(view, index, cx)
                })
                .checked(checked)
                .disabled(!enabled),
            )
        })
}

fn pick_sort_choice(view: &mut ReviewView, choice: usize, cx: &mut Context<ReviewView>) {
    if let Some(mode) = SORT_MODES.get(choice) {
        view.set_sort_mode(*mode, cx)
    }
}

fn get_file_name(path: &str) -> &str {
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

fn get_folder_path(path: &str) -> String {
    path.rsplit_once('/')
        .map_or_else(String::new, |(folder, _)| folder.to_string())
}
