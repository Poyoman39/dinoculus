use std::cmp::Ordering;

#[cfg(not(target_os = "macos"))]
use gpui::Entity;
#[cfg(target_os = "macos")]
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, px, rgb,
};
use gpui_component::Icon;
#[cfg(not(target_os = "macos"))]
use gpui_component::button::{Button, ButtonVariants};
#[cfg(not(target_os = "macos"))]
use gpui_component::menu::{DropdownMenu, PopupMenu};
#[cfg(not(target_os = "macos"))]
use gpui_component::{IconName, Sizable};

use crate::attention::AttentionScores;
use crate::file_icons::SORT_ICON;
use crate::review::ReviewView;
#[cfg(not(target_os = "macos"))]
use crate::review::line_menu::build_menu_item;
use crate::review::path_label::render_path_label;
use crate::review::tree_card::render_diff_stat;
use crate::settings::get_settings;
use crate::spinner::{SpinnerSize, render_spinner};
use crate::theme::{self, Palette};
use crate::tree::{TreeEntry, TreeRow};

type Choice = (&'static str, bool, bool);

type PickChoice = fn(&mut ReviewView, usize, &mut Context<ReviewView>);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum SortMode {
    #[default]
    Default,
    Attention,
    Guided,
}

const SORT_MODES: [SortMode; 3] = [SortMode::Default, SortMode::Attention, SortMode::Guided];

#[derive(Clone, Copy, Default)]
pub(super) struct AttentionSort {
    mode: SortMode,
}

impl AttentionSort {
    pub(super) fn follow_new_scores(self, scores: &AttentionScores) -> Self {
        let auto_sorted = self.mode == SortMode::Default
            && get_settings().attention_auto_sort
            && !scores.is_empty();
        Self {
            mode: if auto_sorted {
                SortMode::Attention
            } else {
                self.mode
            },
        }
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
        let available = match mode {
            SortMode::Default => true,
            SortMode::Attention => !self.attention_scores.is_empty(),
            SortMode::Guided => !self.attention_scores.sections.is_empty(),
        };
        if !available {
            return;
        }
        self.attention_sort = AttentionSort { mode };
        self.guided_section = None;
        self.apply_file_order();
        cx.notify();
    }

    pub(super) fn sort_by_new_scores(&mut self, cx: &mut Context<Self>) {
        if get_settings().attention_auto_sort && !self.is_guided() {
            self.set_sort_mode(SortMode::Attention, cx);
        } else if self.is_attention_sorted() || self.is_guided() {
            self.apply_file_order();
        }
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

    fn list_pill_choices(&self) -> [Choice; 2] {
        [
            ("Re-run analysis", false, true),
            ("Sort by attention", self.is_attention_sorted(), true),
        ]
    }

    fn list_sort_choices(&self) -> [Choice; 3] {
        let sorted = self.is_attention_sorted();
        let guided = self.is_guided();
        [
            ("Default order", !sorted && !guided, true),
            ("Attention", sorted, !self.attention_scores.is_empty()),
            ("Guided", guided, !self.attention_scores.sections.is_empty()),
        ]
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
            .children(self.render_sort_progress(palette).or_else(|| {
                self.render_diff_sum(palette)
                    .map(IntoElement::into_any_element)
            }))
            .child(self.render_sort_button(palette, cx))
    }

    fn render_sort_progress(&self, palette: &Palette) -> Option<AnyElement> {
        let started = self.attention_started.filter(|_| {
            get_settings().attention_auto_sort
                && self.attention_diff_name.as_deref() == self.get_active_name()
        })?;
        Some(
            div()
                .flex()
                .items_center()
                .gap_1p5()
                .pl(px(7.))
                .text_size(px(12.))
                .child(render_spinner("sort-spinner", SpinnerSize::Small))
                .child("Sorting by attention…")
                .child(
                    div()
                        .text_color(rgb(palette.text_muted))
                        .child(format!("{}s", started.elapsed().as_secs())),
                )
                .into_any_element(),
        )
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
    pub(crate) fn click_attention_pill(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.attention_started.is_some() || self.attention_scores.is_empty() {
            self.start_attention(cx);
            return;
        }
        open_choice_menu(self.list_pill_choices(), pick_pill_choice, window, cx);
    }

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
    pub(crate) fn click_attention_pill(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.start_attention(cx);
    }

    pub(crate) fn render_attention_menu_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let view = cx.entity();
        Button::new("attention")
            .outline()
            .small()
            .icon(IconName::Check)
            .label("Attention map")
            .dropdown_menu(move |menu, _, cx| {
                let choices = view.read(cx).list_pill_choices();
                build_choice_menu(menu, &view, choices, pick_pill_choice)
            })
            .into_any_element()
    }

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
fn open_choice_menu<const N: usize>(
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
fn build_choice_menu<const N: usize>(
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

fn pick_pill_choice(view: &mut ReviewView, choice: usize, cx: &mut Context<ReviewView>) {
    if choice == 0 {
        view.start_attention(cx)
    } else {
        view.toggle_attention_sort(cx)
    }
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
