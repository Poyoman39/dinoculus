use std::collections::BTreeSet;
use std::iter::once;
use std::ops::Range;
use std::rc::Rc;

use gpui::{Context, Pixels, Window, px};

use crate::diff::LineRef;
use crate::highlight::spawn_file_highlighting;
use crate::review::diff_lines::LINE_HEIGHT;
use crate::review::rows::get_header_top_padding;
use crate::review::{LIST_OVERDRAW, ReviewView, Row, get_line_anchor};

const FILE_HEADER_BODY_HEIGHT: f32 = 34.;
const NOTE_ROW_HEIGHT: f32 = 80.;

type RowKey = (usize, Option<(usize, usize)>, u8);

impl ReviewView {
    pub(super) fn build_row_tops(&self) -> Rc<[Pixels]> {
        once(0.)
            .chain(self.rows.iter().scan(0., |top: &mut f64, row| {
                *top += f64::from(estimate_row_height(*row));
                Some(*top)
            }))
            .map(|top| px(top as f32))
            .collect()
    }

    pub(super) fn find_row(&self, target: Row) -> Option<usize> {
        let key = self.get_row_key(target);
        let row = self
            .rows
            .partition_point(|row| self.get_row_key(*row) < key);
        (self.rows.get(row) == Some(&target)).then_some(row)
    }

    pub(super) fn get_owning_file(&self, row: Row) -> usize {
        self.get_row_key(row).0
    }

    fn get_row_key(&self, row: Row) -> RowKey {
        match row {
            Row::File(file) => (file, None, 0),
            Row::UnplacedThreads(file) => (file, None, 1),
            Row::Preview(file) => (file, None, 3),
            Row::Hunk(file, hunk) | Row::Expanded(file, hunk, _) => (file, Some((hunk, 0)), 0),
            Row::Tail(file) => (file, Some((self.review.files[file].hunks.len(), 0)), 0),
            Row::Line(anchor) => get_anchor_key(anchor, 1),
            Row::Comment(anchor) => get_anchor_key(anchor, 2),
            Row::Thread(thread) | Row::ResolvedThread(thread) => {
                let placed = &self.threads[thread];
                placed.anchor.map_or(
                    (placed.file.unwrap_or_default(), None, 2),
                    |anchor| get_anchor_key(anchor, 2),
                )
            }
            Row::Editor => self
                .editor
                .as_ref()
                .map_or((0, None, 0), |editor| get_anchor_key(editor.anchor, 2)),
        }
    }

    pub(super) fn get_row_span(&self, row: usize) -> Range<f32> {
        self.row_tops.as_ref().map_or_else(
            || {
                let total = self.rows.len().max(1) as f32;
                row as f32 / total..(row + 1) as f32 / total
            },
            |tops| {
                let total = tops.last().copied().unwrap_or(px(1.)).max(px(1.));
                tops[row] / total..tops[row + 1] / total
            },
        )
    }

    pub(super) fn is_row_in_reach(&self, row: usize) -> bool {
        let top = self.list_state.logical_scroll_top();
        let reach = self.list_state.viewport_bounds().size.height + px(LIST_OVERDRAW / 2.);
        row <= top.item_ix
            || self.row_tops.as_ref().is_none_or(|tops| {
                tops.get(row + 1)
                    .zip(tops.get(top.item_ix))
                    .is_some_and(|(bottom, scrolled)| {
                        *bottom - *scrolled - top.offset_in_item <= reach
                    })
            })
    }

    pub(super) fn highlight_visible_files(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(tops) = self.row_tops.as_ref() else {
            return;
        };
        let top = self.list_state.logical_scroll_top();
        let start = top.item_ix.min(self.rows.len());
        let bottom = tops[start]
            + top.offset_in_item
            + window.viewport_size().height
            + px(LIST_OVERDRAW);
        let end = tops
            .partition_point(|row_top| *row_top < bottom)
            .clamp(start, self.rows.len());
        let files: BTreeSet<usize> = self.rows[start..end]
            .iter()
            .filter_map(get_line_anchor)
            .map(|anchor| anchor.file)
            .filter(|file| !self.highlight_tasks.contains_key(file))
            .collect();
        files.into_iter().for_each(|file| {
            let task = spawn_file_highlighting(self.review.files.clone(), file, cx);
            self.highlight_tasks.insert(file, task);
        });
    }
}

fn get_anchor_key(anchor: LineRef, rank: u8) -> RowKey {
    (anchor.file, Some((anchor.hunk, anchor.line)), rank)
}

fn estimate_row_height(row: Row) -> f32 {
    match row {
        Row::File(file) => get_header_top_padding(file) + FILE_HEADER_BODY_HEIGHT,
        Row::Line(_) | Row::Expanded(..) | Row::Hunk(..) | Row::Tail(_) => LINE_HEIGHT,
        _ => NOTE_ROW_HEIGHT,
    }
}
