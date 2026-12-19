use std::iter::once;

use gpui::{
    AlignSelf, AnyElement, Context, Div, FontWeight, IntoElement, ListOffset, ParentElement,
    Pixels, SharedString, Stateful, Styled, Window, div, prelude::*, px, rgb, rgba,
};

use gpui_component::Icon;

use crate::attention::{ATTENTION_BAR_WIDTH, render_flag_band};
use crate::diff::{FileDiff, FileStatus};
use crate::file_icons::{FOLDER_ICON, FOLDER_OPEN_ICON, get_file_icon};
use crate::review::path_label::{Ellipsis, build_path_tooltip, render_path_label};
use crate::review::{ResizedCard, ReviewView, Row, render_resize_handle};
use crate::scrollbar::{ScrollSource, render_scrollbar_for};
use crate::text_zoom::{self, scaled_px};
use crate::theme::{self, Palette, VIEWED_OPACITY};
use crate::tree::{TreeEntry, TreeNode, TreeRow, build_tree, flatten_tree};
use crate::window_chrome;

const FOLDER_ROW_HEIGHT: f32 = 24.;
const FILE_ROW_HEIGHT: f32 = 28.;
const TREE_TOGGLE_ICON_WIDTH: f32 = 16.;
const TREE_TOGGLE_PADDING: f32 = 4.;
const TREE_TOGGLE_MARGIN: f32 = 4.;
pub(super) const TREE_TOGGLE_WIDTH: f32 =
    TREE_TOGGLE_ICON_WIDTH + 2. * TREE_TOGGLE_PADDING + TREE_TOGGLE_MARGIN;
const INDENT: f32 = 14.;
const TREE_OVERDRAW: f32 = 200.;

#[derive(Default)]
pub(super) struct FlatTree {
    rows: Vec<TreeRow>,
    tops: Vec<Pixels>,
}

impl ReviewView {
    pub(super) fn refresh_tree_rows(&mut self) {
        let rows = if self.is_attention_sorted() {
            self.build_sorted_tree_rows()
        } else {
            flatten_tree(&self.tree, &self.collapsed_folders)
        };
        let tops = once(0.)
            .chain(rows.iter().scan(0., |top: &mut f32, row| {
                *top += get_tree_row_height(row);
                Some(*top)
            }))
            .map(px)
            .collect();
        self.flat_tree = FlatTree { rows, tops };
    }

    pub(super) fn render_tree(
        &self,
        palette: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let FlatTree { rows, tops } = &self.flat_tree;
        let current = self.get_top_file();
        let scrolled = -self.tree_scroll.offset().y;
        let end = tops
            .partition_point(|top| {
                *top < scrolled + window.viewport_size().height + px(TREE_OVERDRAW)
            })
            .min(rows.len());
        let start = tops
            .partition_point(|top| *top <= scrolled - px(TREE_OVERDRAW))
            .saturating_sub(1)
            .min(end);
        let total = tops.last().copied().unwrap_or_default();
        div()
            .flex_none()
            .relative()
            .w(px(self.tree_width))
            .h_full()
            .flex()
            .flex_col()
            .child(
                render_resize_handle(ResizedCard::Tree, cx)
                    .absolute()
                    .top_0()
                    .right_0(),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        div()
                            .id("tree")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.tree_scroll)
                            .pt_1()
                            .pr(px(theme::GAP))
                            .pb_2()
                            .child(div().h(tops[start]))
                            .children(rows[start..end].iter().zip(start..).map(|(row, index)| {
                                self.render_tree_row(index, row, current, palette, cx)
                            }))
                            .child(div().h(total - tops[end])),
                    )
                    .children(render_scrollbar_for(
                        ScrollSource::Element(self.tree_scroll.clone()),
                        "tree-card",
                        theme::GAP,
                        palette,
                        cx,
                    )),
            )
            .child(self.render_dim_switch(palette, cx))
    }

    fn render_tree_row(
        &self,
        index: usize,
        row: &TreeRow,
        current: Option<usize>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let base = div()
            .id(("tree-row", index))
            .flex()
            .items_center()
            .px_1p5()
            .rounded_lg()
            .border_1()
            .border_color(rgba(theme::TRANSPARENT))
            .cursor_pointer()
            .children((0..row.depth).map(|_| render_indent_guide(palette)));
        match &row.entry {
            TreeEntry::Folder {
                name,
                path,
                collapsed,
            } => render_folder_row(base, name, path, *collapsed, palette, cx),
            TreeEntry::File { name, file } => {
                self.render_file_row(base, name, *file, current, palette, cx)
            }
        }
    }

    pub(super) fn render_file_row(
        &self,
        base: Stateful<Div>,
        name: &SharedString,
        file: usize,
        current: Option<usize>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let diff = &self.review.files[file];
        let viewed = self.viewed_files.contains(&diff.path);
        let (icon, color) = get_file_icon(&diff.path);
        let level = self
            .attention_scores
            .hunks
            .iter()
            .filter(|((scored_file, _), _)| *scored_file == file)
            .map(|(_, scored)| scored.level)
            .max();
        base.relative()
            .h(scaled_px(FILE_ROW_HEIGHT))
            .text_size(scaled_px(13.))
            .text_color(rgb(palette.text))
            .map(|row| {
                if current == Some(file) {
                    row.bg(rgb(palette.pill_selected))
                        .border_color(rgb(palette.pill_border))
                } else {
                    row.hover(|style| style.bg(rgb(palette.pill_hover)))
                }
            })
            .on_click(cx.listener(move |view, _, _, cx| view.reveal_file(file, cx)))
            .tooltip(build_path_tooltip(
                diff.path.clone(),
                rgb(palette.text_muted).into(),
            ))
            .when(viewed, |row| row.opacity(VIEWED_OPACITY))
            .when_some(level, |row, level| {
                row.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .h_full()
                        .w(px(14.))
                        .rounded_l(px(7.))
                        .border_l(px(ATTENTION_BAR_WIDTH))
                        .border_color(rgba(level.to_rgba(palette.text_muted))),
                )
            })
            .when(self.has_flagged_lines(file), |row| {
                row.child(render_flag_band(palette).rounded_l(px(7.)))
            })
            .when(!self.review.folder, |row| {
                row.child(render_status_mark(diff.status, palette))
            })
            .child(
                Icon::empty()
                    .path(icon)
                    .flex_none()
                    .ml_1p5()
                    .size(px(13.))
                    .text_color(rgb(color)),
            )
            .child(self.render_file_label(name, file, palette))
            .when(viewed, |row| {
                row.child(
                    div()
                        .flex_none()
                        .pl_2()
                        .text_size(scaled_px(11.))
                        .text_color(rgb(palette.text_muted))
                        .child("✓"),
                )
            })
            .when(!diff.binary && !self.review.folder, |row| {
                row.child(
                    div()
                        .flex_none()
                        .flex()
                        .gap_1()
                        .pl_2()
                        .text_size(scaled_px(11.))
                        .children(render_diff_stat(diff.added, diff.removed, palette)),
                )
            })
            .into_any_element()
    }

    pub(super) fn reveal_file(&mut self, file: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.find_row(Row::File(file)) {
            self.list_state.scroll_to(ListOffset {
                item_ix: row,
                offset_in_item: px(0.),
            });
            cx.notify();
        }
    }

    fn toggle_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        if !self.collapsed_folders.remove(path) {
            self.collapsed_folders.insert(path.to_string());
        }
        self.refresh_tree_rows();
        cx.notify();
    }

    fn toggle_tree(&mut self, cx: &mut Context<Self>) {
        self.tree_visible = !self.tree_visible;
        cx.notify();
    }
}

fn get_tree_row_height(row: &TreeRow) -> f32 {
    text_zoom::scale(match row.entry {
        TreeEntry::Folder { .. } => FOLDER_ROW_HEIGHT,
        TreeEntry::File { .. } => FILE_ROW_HEIGHT,
    })
}

fn render_folder_row(
    base: Stateful<Div>,
    name: &SharedString,
    path: &str,
    collapsed: bool,
    palette: &Palette,
    cx: &mut Context<ReviewView>,
) -> AnyElement {
    let folder_path = path.to_string();
    base.h(scaled_px(FOLDER_ROW_HEIGHT))
        .text_size(scaled_px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(palette.text_muted))
        .hover(|style| style.text_color(rgb(palette.text)))
        .on_click(cx.listener(move |view, _, _, cx| view.toggle_folder(&folder_path, cx)))
        .child(
            div()
                .flex_none()
                .flex()
                .justify_center()
                .w(px(INDENT))
                .text_color(rgb(palette.text_faint))
                .text_size(scaled_px(theme::CHEVRON_SIZE))
                .child(if collapsed { "▸" } else { "▾" }),
        )
        .child(
            Icon::empty()
                .path(if collapsed {
                    FOLDER_ICON
                } else {
                    FOLDER_OPEN_ICON
                })
                .flex_none()
                .mr_1p5()
                .size(px(13.))
                .text_color(rgb(palette.text_muted)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .child(render_path_label(name.clone(), Ellipsis::Middle)),
        )
        .into_any_element()
}

pub(super) fn render_tree_toggle(
    visible: bool,
    palette: &Palette,
    cx: &mut Context<ReviewView>,
) -> impl IntoElement {
    let color = if visible {
        palette.text_muted
    } else {
        palette.text_faint
    };
    window_chrome::prevent_titlebar_drag(
        div()
            .id("sidebar-toggle")
            .flex_none()
            .p(px(TREE_TOGGLE_PADDING))
            .mr(px(TREE_TOGGLE_MARGIN))
            .rounded_md()
            .cursor_pointer()
            .hover(|style| style.bg(rgb(palette.hover)))
            .on_click(cx.listener(|view, _, _, cx| {
                cx.stop_propagation();
                view.toggle_tree(cx);
            }))
            .child(
                div()
                    .w(px(TREE_TOGGLE_ICON_WIDTH))
                    .h(px(12.))
                    .flex()
                    .rounded(px(3.))
                    .border_1()
                    .border_color(rgb(color))
                    .child(
                        div()
                            .w(px(5.))
                            .h_full()
                            .border_r_1()
                            .border_color(rgb(color))
                            .when(visible, |bar| bar.bg(rgba(palette.scroll_thumb))),
                    ),
            ),
    )
}

fn render_indent_guide(palette: &Palette) -> impl IntoElement {
    div()
        .flex_none()
        .w(px(INDENT))
        .map(|mut guide| {
            guide.style().align_self = Some(AlignSelf::Stretch);
            guide
        })
        .my(px(-1.))
        .flex()
        .justify_center()
        .child(div().w(px(1.)).h_full().bg(rgb(palette.guide)))
}

fn render_status_mark(status: FileStatus, palette: &Palette) -> impl IntoElement {
    let mark = div()
        .flex_none()
        .size(px(12.))
        .flex()
        .items_center()
        .justify_center();
    match status {
        FileStatus::Modified => {
            mark.child(div().size(px(6.)).rounded_full().bg(rgb(palette.accent)))
        }
        FileStatus::Added => render_boxed_mark(mark, true, palette.added_text),
        FileStatus::Deleted => render_boxed_mark(mark, false, palette.removed_text),
    }
}

fn render_boxed_mark(mark: gpui::Div, with_vertical_bar: bool, color: u32) -> gpui::Div {
    mark.rounded(px(3.))
        .border_1()
        .border_color(rgb(color))
        .child(
            div()
                .relative()
                .size(px(6.))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .top(px(2.5))
                        .w(px(6.))
                        .h(px(1.))
                        .bg(rgb(color)),
                )
                .when(with_vertical_bar, |sign| {
                    sign.child(
                        div()
                            .absolute()
                            .top_0()
                            .left(px(2.5))
                            .w(px(1.))
                            .h(px(6.))
                            .bg(rgb(color)),
                    )
                }),
        )
}

pub(super) fn render_diff_stat(added: usize, removed: usize, palette: &Palette) -> [Div; 2] {
    [
        div()
            .text_color(rgb(palette.added_text))
            .child(format!("+{added}")),
        div()
            .text_color(rgb(palette.removed_text))
            .child(format!("−{removed}")),
    ]
}

pub(super) fn build_file_tree(files: &[FileDiff]) -> Vec<TreeNode> {
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_ref()).collect();
    build_tree(&paths)
}
