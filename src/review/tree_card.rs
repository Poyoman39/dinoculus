use std::sync::Arc;

use cpui::{CursorIcon, Font, FontWeight, IconName, Response, Style, Ui};

use crate::attention::ATTENTION_BAR_WIDTH;
use crate::diff::{FileDiff, FileStatus};
use crate::file_icons::show_file_icon;
use crate::review::attention_sort::show_file_label;
use crate::review::diff_lines::show_flag_band;
use crate::review::dim::show_dim_switch;
use crate::review::path_label::{Ellipsis, show_path_label, show_path_tooltip};
use crate::review::{ReviewView, Row, RowScroll};
use crate::theme::{self, Palette, VIEWED_OPACITY, rgb, rgba};
use crate::tree::{TreeEntry, TreeNode, TreeRow, build_tree, flatten_tree};

const FOLDER_ROW_HEIGHT: f32 = 24.;
const FILE_ROW_HEIGHT: f32 = 28.;
const INDENT: f32 = 14.;
const ROW_RADIUS: f32 = 8.;
const ROW_PADDING: f32 = 6.;
const ICON_SIZE: f32 = 13.;
const SMALL_TEXT_SIZE: f32 = 11.;
const STATUS_MARK_SIZE: f32 = 12.;
const STATUS_SIGN_SIZE: f32 = 6.;
const TOGGLE_WIDTH: f32 = 16.;
const TOGGLE_HEIGHT: f32 = 12.;
const TOGGLE_BAR_WIDTH: f32 = 5.;

#[derive(Default)]
pub(super) struct FlatTree {
    rows: Vec<TreeRow>,
}

#[derive(Default)]
pub(super) struct TreeUi {}

#[derive(Hash)]
enum RowKey<'r> {
    Folder(&'r str),
    File(usize),
}

enum TreeClick {
    Folder(Arc<str>),
    File(usize),
}

impl ReviewView {
    pub(super) fn refresh_tree_rows(&mut self) {
        let rows = if self.is_attention_sorted() {
            self.build_sorted_tree_rows()
        } else {
            flatten_tree(&self.tree, &self.collapsed_folders)
        };
        self.flat_tree = FlatTree { rows };
    }

    pub(super) fn reveal_file(&mut self, file: usize) {
        if let Some(row) = self.find_row(Row::File(file)) {
            self.request_scroll(RowScroll::Top(row, 0.));
        }
    }

    fn toggle_folder(&mut self, path: &str) {
        if !self.collapsed_folders.remove(path) {
            self.collapsed_folders.insert(path.to_string());
        }
        self.refresh_tree_rows();
    }

    fn toggle_tree(&mut self) {
        self.tree_visible = !self.tree_visible;
    }
}

pub(super) fn show(view: &mut ReviewView, ui: &mut Ui<'_>) {
    ui.column().fill().children(|ui| {
        if let Some(click) = show_tree_list(view, ui) {
            match click {
                TreeClick::Folder(path) => view.toggle_folder(&path),
                TreeClick::File(file) => view.reveal_file(file),
            }
        }
        show_dim_switch(view, ui);
    });
}

fn show_tree_list(view: &mut ReviewView, ui: &mut Ui<'_>) -> Option<TreeClick> {
    let palette = theme::get_palette(ui);
    let current = view.get_top_file();
    let mut click = None;
    let style = Style::column().w_fill().h_fill().pt(4).pr(theme::GAP).pb(8);
    ui.list(view.flat_tree.rows.len())
        .estimated_row_height(FILE_ROW_HEIGHT)
        .style(style)
        .row_key(|index| match &view.flat_tree.rows[index].entry {
            TreeEntry::Folder { path, .. } => RowKey::Folder(path),
            TreeEntry::File { file, .. } => RowKey::File(*file),
        })
        .show(|ui, index| {
            let TreeRow { depth, entry } = &view.flat_tree.rows[index];
            let depth = *depth;
            match entry {
                TreeEntry::Folder {
                    name,
                    path,
                    collapsed,
                } => {
                    let path = path.clone();
                    if show_folder_row(ui, name, depth, *collapsed, palette).clicked() {
                        click = Some(TreeClick::Folder(path));
                    }
                }
                TreeEntry::File { name, file } => {
                    let (name, file) = (name.clone(), *file);
                    if show_file_row_at(view, ui, &name, file, current, depth).clicked() {
                        click = Some(TreeClick::File(file));
                    }
                }
            }
        });
    click
}

pub(super) fn show_file_row(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    name: &str,
    file: usize,
    current: Option<usize>,
) -> Response {
    show_file_row_at(view, ui, name, file, current, 0)
}

fn show_file_row_at(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    name: &str,
    file: usize,
    current: Option<usize>,
    depth: usize,
) -> Response {
    let palette = theme::get_palette(ui);
    let diff = &view.review.files[file];
    let path = diff.path.clone();
    let (status, added, removed) = (diff.status, diff.added, diff.removed);
    let folder = view.review.folder;
    let show_stat = !diff.binary && !folder;
    let viewed = view.viewed_files.contains(&path);
    let flagged = view.has_flagged_lines(file);
    let level = view
        .attention_scores
        .hunks
        .iter()
        .filter(|((scored_file, _), _)| *scored_file == file)
        .map(|(_, scored)| scored.level)
        .max();
    let selected = current == Some(file);
    let (_, response) = ui
        .row()
        .w_fill()
        .h(FILE_ROW_HEIGHT)
        .px(ROW_PADDING)
        .rounded(ROW_RADIUS)
        .overflow_hidden()
        .text_color(rgb(palette.text))
        .text_size(theme::BODY_SIZE)
        .border(
            1,
            if selected {
                rgb(palette.pill_border)
            } else {
                rgba(theme::TRANSPARENT)
            },
        )
        .when(selected, |row| row.bg(rgb(palette.pill_selected)))
        .when(viewed, |row| row.opacity(VIEWED_OPACITY))
        .when(!selected, |row| {
            row.hover(|style| style.bg(rgb(palette.pill_hover)))
        })
        .children_with_response(|ui| {
            if let Some(level) = level {
                ui.row()
                    .absolute()
                    .left(0)
                    .top(0)
                    .bottom(0)
                    .w(ATTENTION_BAR_WIDTH)
                    .bg(rgba(level.to_rgba(palette.text_muted)))
                    .children(|_| {});
            }
            if flagged {
                show_flag_band(ui);
            }
            show_indent_guides(ui, depth, palette);
            if !folder {
                show_status_mark(ui, status, palette);
            }
            ui.row()
                .ml(ROW_PADDING)
                .children(|ui| show_file_icon(ui, &path));
            ui.row()
                .w_fill()
                .pl(ROW_PADDING)
                .children(|ui| show_file_label(view, ui, name, file));
            if viewed {
                ui.row().pl(8).children(|ui| {
                    ui.text("✓")
                        .text_size(SMALL_TEXT_SIZE)
                        .text_color(rgb(palette.text_muted));
                });
            }
            if show_stat {
                ui.row()
                    .pl(8)
                    .gap(4)
                    .text_size(SMALL_TEXT_SIZE)
                    .children(|ui| show_diff_stat(ui, added, removed));
            }
        });
    show_path_tooltip(ui, &response, &path);
    if response.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    response
}

fn show_folder_row(
    ui: &mut Ui<'_>,
    name: &str,
    depth: usize,
    collapsed: bool,
    palette: &Palette,
) -> Response {
    let hovered = ui.local("hovered", || false);
    let (_, response) = ui
        .row()
        .w_fill()
        .h(FOLDER_ROW_HEIGHT)
        .px(ROW_PADDING)
        .border(1, rgba(theme::TRANSPARENT))
        .text_color(rgb(if hovered {
            palette.text
        } else {
            palette.text_muted
        }))
        .children_with_response(|ui| {
            show_indent_guides(ui, depth, palette);
            ui.row().w(INDENT).justify_center().children(|ui| {
                ui.text(if collapsed { "▸" } else { "▾" })
                    .text_size(theme::CHEVRON_SIZE)
                    .text_color(rgb(palette.text_faint));
            });
            ui.row().mr(ROW_PADDING).children(|ui| {
                ui.icon(if collapsed {
                    IconName::Folder
                } else {
                    IconName::FolderOpen
                })
                .size(ICON_SIZE)
                .text_color(rgb(palette.text_muted));
            });
            show_path_label(
                ui,
                name,
                Ellipsis::Middle,
                Font::ui(SMALL_TEXT_SIZE).weight(FontWeight::SEMIBOLD),
                None,
            );
        });
    ui.local_mut("hovered", || false, |value| *value = response.hovered());
    if response.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    response
}

fn show_indent_guides(ui: &mut Ui<'_>, depth: usize, palette: &Palette) {
    for _ in 0..depth {
        ui.row()
            .w(INDENT)
            .self_stretch()
            .my(-1)
            .justify_center()
            .items_stretch()
            .children(|ui| {
                ui.row().w(1).bg(rgb(palette.guide)).children(|_| {});
            });
    }
}

fn show_status_mark(ui: &mut Ui<'_>, status: FileStatus, palette: &Palette) {
    let mark = ui.row().size(STATUS_MARK_SIZE, STATUS_MARK_SIZE).center();
    match status {
        FileStatus::Modified => mark.children(|ui| {
            ui.row()
                .size(STATUS_SIGN_SIZE, STATUS_SIGN_SIZE)
                .rounded_full()
                .bg(rgb(palette.accent))
                .children(|_| {});
        }),
        FileStatus::Added => show_boxed_sign(mark, true, palette.added_text),
        FileStatus::Deleted => show_boxed_sign(mark, false, palette.removed_text),
    }
}

fn show_boxed_sign(mark: cpui::Container<'_, '_>, with_vertical_bar: bool, color: u32) {
    let sign_offset = (STATUS_SIGN_SIZE - 1.) / 2.;
    mark.rounded(3).border(1, rgb(color)).children(|ui| {
        ui.stack()
            .size(STATUS_SIGN_SIZE, STATUS_SIGN_SIZE)
            .children(|ui| {
                ui.row()
                    .absolute()
                    .left(0)
                    .top(sign_offset)
                    .size(STATUS_SIGN_SIZE, 1)
                    .bg(rgb(color))
                    .children(|_| {});
                if with_vertical_bar {
                    ui.row()
                        .absolute()
                        .top(0)
                        .left(sign_offset)
                        .size(1, STATUS_SIGN_SIZE)
                        .bg(rgb(color))
                        .children(|_| {});
                }
            });
    });
}

pub(super) fn show_tree_toggle(view: &mut ReviewView, ui: &mut Ui<'_>) {
    let palette = theme::get_palette(ui);
    let visible = view.tree_visible;
    let color = rgb(if visible {
        palette.text_muted
    } else {
        palette.text_faint
    });
    let (_, response) = ui
        .row()
        .p(4)
        .mr(4)
        .rounded_md()
        .hover(|style| style.bg(rgb(palette.hover)))
        .children_with_response(|ui| {
            ui.row()
                .size(TOGGLE_WIDTH, TOGGLE_HEIGHT)
                .items_stretch()
                .rounded(3)
                .border(1, color)
                .children(|ui| {
                    ui.row()
                        .w(TOGGLE_BAR_WIDTH)
                        .when(visible, |bar| bar.bg(rgba(palette.scroll_thumb)))
                        .children(|_| {});
                    ui.row().w(1).bg(color).children(|_| {});
                });
        });
    if response.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    if response.clicked() {
        view.toggle_tree();
    }
}

pub(super) fn show_diff_stat(ui: &mut Ui<'_>, added: usize, removed: usize) {
    let palette = theme::get_palette(ui);
    ui.text(format_args!("+{added}"))
        .text_color(rgb(palette.added_text));
    ui.text(format_args!("−{removed}"))
        .text_color(rgb(palette.removed_text));
}

pub(super) fn build_file_tree(files: &[FileDiff]) -> Vec<TreeNode> {
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_ref()).collect();
    build_tree(&paths)
}
