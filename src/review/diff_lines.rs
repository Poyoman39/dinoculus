use std::ops::Range;

use cpui::Ui;

use crate::diff::LineRef;
use crate::highlight::Token;
use crate::review::{Direction, EXPAND_STEP, ReviewView};

const MARKER_WIDTH: f32 = 20.;
const NUMBER_WIDTH: f32 = 52.;
const SIGN_WIDTH: f32 = 20.;
const GUTTER_WIDTH: f32 = MARKER_WIDTH + 2. * NUMBER_WIDTH + SIGN_WIDTH;
const FOLDER_GUTTER_WIDTH: f32 = MARKER_WIDTH + NUMBER_WIDTH;
pub(super) const LINE_HEIGHT: f32 = 20.;

impl ReviewView {
    pub(super) fn get_gutter_width(&self) -> f32 {
        if self.review.folder {
            FOLDER_GUTTER_WIDTH
        } else {
            GUTTER_WIDTH
        }
    }

    fn list_gap_buttons(
        &self,
        file: usize,
        gap: usize,
    ) -> (u32, &'static [(&'static str, Direction)]) {
        let hidden = self
            .get_gap_lines(file, gap)
            .map_or(0, |lines| lines.count_hidden());
        let tail = gap == self.review.files[file].hunks.len();
        let buttons: &[(&str, Direction)] = match (hidden, gap, tail) {
            (0, _, _) => &[],
            (1..=EXPAND_STEP, _, true) => &[("↕", Direction::Down)],
            (1..=EXPAND_STEP, _, false) => &[("↕", Direction::Up)],
            (_, 0, _) => &[("↑", Direction::Up)],
            (_, _, true) => &[("↓", Direction::Down)],
            _ => &[("↓", Direction::Down), ("↑", Direction::Up)],
        };
        (hidden, buttons)
    }

    pub(super) fn track_command(&mut self, held: bool) {
        self.command_held = held;
    }

    fn track_hovered_word(&mut self, word: Option<(LineRef, Range<usize>)>) {
        self.hovered_word = word;
    }

    fn find_underlined_word(&self, anchor: LineRef) -> Option<Range<usize>> {
        self.hovered_word
            .as_ref()
            .filter(|(line, _)| self.command_held && *line == anchor)
            .map(|(_, range)| range.clone())
    }

    fn get_line_spans(&self, anchor: LineRef) -> &[(Range<usize>, Token)] {
        self.highlights
            .get(anchor.file)
            .and_then(Option::as_ref)
            .and_then(|file| file.get(anchor.hunk))
            .and_then(|hunk| hunk.get(anchor.line))
            .map_or(&[], Vec::as_slice)
    }
}

pub(super) fn show_flag_band(ui: &mut Ui<'_>) {
    ui.text("⚑");
}
