use std::collections::BTreeSet;
use std::ops::Range;

use cpui::Ui;

use crate::review::threads::PlacedThread;
use crate::review::{ReviewView, Row};
use crate::theme::Palette;

const UNPLACED_BAR_ALPHA: u32 = 0x8c;

impl ReviewView {
    pub(super) fn get_thread_row(&self, thread: usize) -> Row {
        if self.threads[thread].thread.resolved {
            Row::ResolvedThread(thread)
        } else {
            Row::Thread(thread)
        }
    }

    pub(super) fn build_unplaced_rows(&self, file: usize) -> Vec<Row> {
        let header = self
            .find_unplaced(file)
            .next()
            .map(|_| Row::UnplacedThreads(file));
        let cards = self
            .find_unplaced(file)
            .filter(|thread| self.is_thread_expanded(*thread))
            .map(Row::Thread);
        header.into_iter().chain(cards).collect()
    }

    pub(super) fn build_comment_marks(&self, palette: &Palette) -> Vec<(Range<f32>, u32)> {
        let colors = [
            self.review.mode.get_mode_colors(palette).accent,
            palette.github_mark,
        ];
        let find_mark_row = |file: usize, row: Row| {
            if self.collapsed_files.contains(&self.review.files[file].path) {
                self.find_row(Row::File(file))
            } else {
                self.find_row(row)
            }
        };
        let drafts = self
            .comments
            .keys()
            .filter_map(|anchor| find_mark_row(anchor.file, Row::Line(*anchor)))
            .map(|row| (row, 0));
        let threads = self
            .threads
            .iter()
            .filter_map(|placed| {
                let file = placed.file?;
                find_mark_row(
                    file,
                    placed.anchor.map_or(Row::UnplacedThreads(file), Row::Line),
                )
            })
            .map(|row| (row, 1));
        let marks: BTreeSet<(usize, usize)> = drafts.chain(threads).collect();
        marks
            .into_iter()
            .map(|(row, kind)| (self.get_row_span(row), colors[kind] << 8 | 0xff))
            .collect()
    }

    fn find_unplaced(&self, file: usize) -> impl Iterator<Item = usize> {
        self.threads
            .iter()
            .enumerate()
            .filter(move |(_, placed)| is_unplaced(placed, file))
            .map(|(index, _)| index)
    }

    pub(super) fn describe_unplaced(&self, file: usize) -> String {
        let count = self.find_unplaced(file).count();
        let resolved = self
            .find_unplaced(file)
            .filter(|thread| self.threads[*thread].thread.resolved)
            .count();
        let comments = format_count(count, "comment", "comments");
        match resolved {
            0 => format!("{comments} outside the diff"),
            _ => format!("{comments} outside the diff · {resolved} resolved"),
        }
    }

    pub(super) fn is_thread_expanded(&self, thread: usize) -> bool {
        self.expanded_threads
            .contains(&self.threads[thread].thread.id)
    }

    pub(super) fn is_unplaced_expanded(&self, file: usize) -> bool {
        self.find_unplaced(file)
            .all(|thread| self.is_thread_expanded(thread))
    }

    pub(super) fn toggle_thread(&mut self, thread: usize) {
        let id = &self.threads[thread].thread.id;
        if !self.expanded_threads.remove(id) {
            self.expanded_threads.insert(id.clone());
        }
        self.cancel_selection();
    }

    pub(super) fn toggle_unplaced(&mut self, file: usize) {
        let ids: Vec<String> = self
            .find_unplaced(file)
            .map(|thread| self.threads[thread].thread.id.clone())
            .collect();
        if self.is_unplaced_expanded(file) {
            self.expanded_threads.retain(|id| !ids.contains(id));
        } else {
            self.expanded_threads.extend(ids);
        }
        self.set_file_collapsed(file, false);
        self.sync_rows();
    }
}

fn is_unplaced(placed: &PlacedThread, file: usize) -> bool {
    placed.anchor.is_none() && placed.file == Some(file)
}

pub(super) fn format_count(count: usize, singular: &str, plural: &str) -> String {
    match count {
        1 => format!("1 {singular}"),
        _ => format!("{count} {plural}"),
    }
}

pub(super) fn show_unplaced_threads(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    row: usize,
    file: usize,
) {
    ui.text(format_args!("{row}: {}", view.describe_unplaced(file)));
}
