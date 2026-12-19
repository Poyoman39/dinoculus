use cpui::{Response, Ui};

use crate::button::ButtonSize;
use crate::review::diff_lines::LINE_HEIGHT;
use crate::review::guided::{self, BUTTON_INSET};
use crate::review::{ReviewView, Row, RowScroll, inline_notes, thread_markers};

const PREVIEW_HEIGHT: f32 = 360.;
const FIRST_FILE_HEADER_TOP_PADDING: f32 = 8.;
const FILE_HEADER_TOP_PADDING: f32 = 16.;
const STICKY_HEADER_TOP_PADDING: f32 = 4.;
const CHEVRON_GLYPH_RAISE: f32 = 1.5;

#[derive(Default)]
pub(super) struct DiffUi {}

impl ReviewView {
    fn get_file_row_padding(&self, row: usize, file: usize) -> f32 {
        if row > 0 && matches!(self.rows.get(row - 1), Some(Row::Step(_))) {
            BUTTON_INSET
        } else {
            get_header_top_padding(file)
        }
    }

    fn describe_empty_diff(&self) -> String {
        if self.search.filtering {
            "No results".to_string()
        } else if self.review.folder {
            "No files".to_string()
        } else {
            format!("No changes against {}", self.review.refs.base)
        }
    }
}

pub(super) fn show_diff(view: &mut ReviewView, ui: &mut Ui<'_>) {
    if view.rows.is_empty() {
        ui.text(view.describe_empty_diff());
        return;
    }
    let list = ui
        .list(view.rows.len())
        .estimated_row_height(LINE_HEIGHT)
        .fill()
        .show(|ui, row| show_row(view, ui, row));
    (view.diff_scroll.top, view.diff_scroll.top_offset) = ui.top_row(&list);
    match view.diff_scroll.request.take() {
        Some(RowScroll::Top(row, offset)) => ui.set_top_row(&list, row, offset),
        Some(RowScroll::Reveal(row)) => ui.scroll_to_row(&list, row),
        None => {}
    }
}

fn show_row(view: &mut ReviewView, ui: &mut Ui<'_>, row: usize) {
    match view.rows.get(row).copied() {
        Some(Row::Step(file)) => guided::show_step_row(view, ui, file),
        Some(Row::Thread(thread)) => inline_notes::show_inline_thread(view, ui, row, thread),
        Some(Row::ResolvedThread(thread)) => {
            inline_notes::show_resolved_thread(view, ui, row, thread)
        }
        Some(Row::Comment(anchor)) => inline_notes::show_inline_comment(view, ui, row, anchor),
        Some(Row::Editor) => inline_notes::show_editor(view, ui),
        Some(Row::UnplacedThreads(file)) => {
            thread_markers::show_unplaced_threads(view, ui, row, file)
        }
        Some(Row::File(file)) => {
            ui.text(view.review.files[file].path.as_ref()).mono();
        }
        Some(Row::Line(anchor)) => {
            ui.text(view.get_diff_line(anchor).text.as_ref()).mono();
        }
        Some(Row::Preview(_) | Row::Hunk(..) | Row::Expanded(..) | Row::Tail(_)) | None => {
            ui.text("");
        }
    }
}

pub(super) fn show_collapse_chevron(ui: &mut Ui<'_>, collapsed: bool) {
    ui.text(if collapsed { "▸" } else { "▾" });
}

pub(super) fn show_viewed_button(
    ui: &mut Ui<'_>,
    size: ButtonSize,
    viewed: bool,
    label: &str,
) -> Response {
    ui.button(label)
        .small()
        .when(matches!(size, ButtonSize::Regular) || viewed, |button| {
            button.outline()
        })
        .response()
}

pub(super) fn get_header_top_padding(file: usize) -> f32 {
    if file == 0 {
        FIRST_FILE_HEADER_TOP_PADDING
    } else {
        FILE_HEADER_TOP_PADDING
    }
}
