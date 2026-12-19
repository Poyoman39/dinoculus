use std::collections::BTreeSet;
use std::iter::once;
use std::ops::Range;
use std::rc::Rc;

use crate::diff::LineRef;
use crate::highlight::spawn_file_highlighting;
use crate::review::diff_lines::LINE_HEIGHT;
use crate::review::rows::get_header_top_padding;
use crate::review::{LIST_OVERDRAW, ReviewView, Row, get_line_anchor};

const FILE_HEADER_BODY_HEIGHT: f32 = 34.;
const NOTE_ROW_HEIGHT: f32 = 80.;

type RowKey = (usize, Option<(usize, usize)>, u8);

impl ReviewView {
    pub(super) fn build_row_tops(&self) -> Rc<[f32]> {
        once(0.)
            .chain(self.rows.iter().scan(0., |top: &mut f32, row| {
                *top += estimate_row_height(*row);
                Some(*top)
            }))
            .collect()
    }

    pub(super) fn find_row(&self, target: Row) -> Option<usize> {
        find_sorted_row(&self.rows, target, |row| {
            let (file, at, rank) = self.get_row_key(row);
            (
                self.file_ranks.get(file).copied().unwrap_or(usize::MAX),
                at,
                rank,
            )
        })
    }

    pub(super) fn get_owning_file(&self, row: Row) -> usize {
        self.get_row_key(row).0
    }

    fn get_row_key(&self, row: Row) -> RowKey {
        match row {
            Row::Step(file) => (file, None, 0),
            Row::File(file) => (file, None, 1),
            Row::UnplacedThreads(file) => (file, None, 2),
            Row::Preview(file) => (file, None, 4),
            Row::Hunk(file, hunk) | Row::Expanded(file, hunk, _) => (file, Some((hunk, 0)), 0),
            Row::Tail(file) => (file, Some((self.review.files[file].hunks.len(), 0)), 0),
            Row::Line(anchor) => get_anchor_key(anchor, 1),
            Row::Comment(anchor) => get_anchor_key(anchor, 2),
            Row::Thread(thread) | Row::ResolvedThread(thread) => {
                let placed = &self.threads[thread];
                placed
                    .anchor
                    .map_or((placed.file.unwrap_or_default(), None, 3), |anchor| {
                        get_anchor_key(anchor, 2)
                    })
            }
            Row::Editor => self
                .editor
                .as_ref()
                .map_or((0, None, 0), |editor| get_anchor_key(editor.anchor, 2)),
        }
    }

    pub(super) fn get_row_span(&self, row: usize) -> Range<f32> {
        let tops = &self.row_tops;
        let total = tops.last().copied().unwrap_or(1.).max(1.);
        tops[row] / total..tops[row + 1] / total
    }

    pub(super) fn is_row_in_reach(&self, row: usize) -> bool {
        let scroll = &self.diff_scroll;
        let reach = scroll.viewport + LIST_OVERDRAW / 2.;
        row <= scroll.top
            || self
                .row_tops
                .get(row + 1)
                .zip(self.row_tops.get(scroll.top))
                .is_some_and(|(bottom, scrolled)| *bottom - *scrolled - scroll.top_offset <= reach)
    }

    pub(super) fn highlight_visible_files(&mut self) {
        if !self.review.folder {
            return;
        }
        let tops = &self.row_tops;
        let scroll = &self.diff_scroll;
        let start = scroll.top.min(self.rows.len());
        let bottom = tops[start] + scroll.top_offset + scroll.viewport + LIST_OVERDRAW;
        let end = tops
            .partition_point(|row_top| *row_top < bottom)
            .clamp(start, self.rows.len());
        let files: BTreeSet<usize> = self.rows[start..end]
            .iter()
            .filter_map(get_line_anchor)
            .map(|anchor| anchor.file)
            .filter(|file| !self.highlight_requested.contains(file))
            .collect();
        files.into_iter().for_each(|file| {
            let deliver = self.tasks.build_highlight_sink();
            spawn_file_highlighting(self.review.files.clone(), file, move |highlighted| {
                deliver(highlighted);
            });
            self.highlight_requested.insert(file);
        });
    }
}

pub(super) fn build_file_ranks(rows: &[Row], file_count: usize) -> Vec<usize> {
    rows.iter()
        .filter_map(|row| match row {
            Row::File(file) | Row::Step(file) => Some(*file),
            _ => None,
        })
        .enumerate()
        .fold(vec![usize::MAX; file_count], |mut ranks, (rank, file)| {
            ranks[file] = rank;
            ranks
        })
}

fn find_sorted_row(rows: &[Row], target: Row, get_key: impl Fn(Row) -> RowKey) -> Option<usize> {
    let key = get_key(target);
    let row = rows.partition_point(|row| get_key(*row) < key);
    (rows.get(row) == Some(&target)).then_some(row)
}

fn get_anchor_key(anchor: LineRef, rank: u8) -> RowKey {
    (anchor.file, Some((anchor.hunk, anchor.line)), rank)
}

pub(super) fn estimate_row_height(row: Row) -> f32 {
    match row {
        Row::File(file) => get_header_top_padding(file) + FILE_HEADER_BODY_HEIGHT,
        Row::Line(_) | Row::Expanded(..) | Row::Hunk(..) | Row::Tail(_) => LINE_HEIGHT,
        _ => NOTE_ROW_HEIGHT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_file_rows_in_attention_order() {
        let line = |file| {
            Row::Line(LineRef {
                file,
                hunk: 0,
                line: 0,
            })
        };
        let rows = [Row::File(2), line(2), Row::File(0), line(0), Row::File(1)];
        let ranks = build_file_ranks(&rows, 4);
        assert_eq!(ranks, vec![1, 2, 0, usize::MAX]);
        let get_key = |row: Row| match row {
            Row::File(file) => (ranks.get(file).copied().unwrap_or(usize::MAX), None, 0),
            Row::Line(anchor) => {
                let (file, at, rank) = get_anchor_key(anchor, 1);
                (ranks[file], at, rank)
            }
            _ => unreachable!(),
        };
        let found: Vec<_> = (0..4)
            .map(|file| find_sorted_row(&rows, Row::File(file), get_key))
            .collect();
        let expected: Vec<_> = (0..4)
            .map(|file| rows.iter().position(|row| *row == Row::File(file)))
            .collect();
        assert_eq!(found, expected);
        assert_eq!(found[3], None);
    }
}
