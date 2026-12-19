use std::iter::once;

use cpui::{Response, Ui};

use crate::diff::FileDiff;
use crate::review::{ReviewView, Row, RowScroll};
use crate::tree::{TreeEntry, TreeNode, TreeRow, build_tree, flatten_tree};

const FOLDER_ROW_HEIGHT: f32 = 24.;
const FILE_ROW_HEIGHT: f32 = 28.;
const INDENT: f32 = 14.;

#[derive(Default)]
pub(super) struct FlatTree {
    rows: Vec<TreeRow>,
    tops: Vec<f32>,
}

#[derive(Default)]
pub(super) struct TreeUi {}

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
            .collect();
        self.flat_tree = FlatTree { rows, tops };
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
    ui.text(format_args!("{} tree rows", view.flat_tree.rows.len()));
}

pub(super) fn show_file_row(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    name: &str,
    file: usize,
    current: Option<usize>,
) -> Response {
    let viewed = view.viewed_files.contains(&view.review.files[file].path);
    ui.button(name)
        .ghost()
        .when(current == Some(file) || viewed, |button| button.outline())
        .response()
}

pub(super) fn show_tree_toggle(view: &mut ReviewView, ui: &mut Ui<'_>) {
    if ui.button("Tree").ghost().small().clicked() {
        view.toggle_tree();
    }
}

pub(super) fn show_diff_stat(ui: &mut Ui<'_>, added: usize, removed: usize) {
    ui.text(format_args!("+{added} −{removed}"));
}

fn get_tree_row_height(row: &TreeRow) -> f32 {
    match row.entry {
        TreeEntry::Folder { .. } => FOLDER_ROW_HEIGHT,
        TreeEntry::File { .. } => FILE_ROW_HEIGHT,
    }
}

pub(super) fn build_file_tree(files: &[FileDiff]) -> Vec<TreeNode> {
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_ref()).collect();
    build_tree(&paths)
}
