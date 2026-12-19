use std::ops::Range;
use std::time::{Duration, Instant};

use cpui::Ui;

use crate::review::{ReviewView, Row};

const SLIDE_DURATION: Duration = Duration::from_millis(180);
const FADE_DROP: f32 = 8.;

pub(super) struct CollapseSlide {
    start: Instant,
    moved: usize,
    shift: f32,
    faded: Range<usize>,
}

impl ReviewView {
    pub(super) fn set_file_collapsed_animated(&mut self, file: usize, collapsed: bool) {
        self.set_file_collapsed(file, collapsed);
    }

    pub(super) fn advance_collapse_slide(&mut self, ui: &mut Ui<'_>) {
        match self
            .collapse_slide
            .as_ref()
            .map(|slide| slide.start.elapsed() < SLIDE_DURATION)
        {
            Some(true) => ui.request_repaint(),
            Some(false) => self.collapse_slide = None,
            None => {}
        }
    }

    fn find_body_end(&self, header: usize) -> usize {
        self.rows
            .iter()
            .skip(header + 1)
            .position(|row| matches!(row, Row::File(_) | Row::Step(_)))
            .map_or(self.rows.len(), |offset| header + 1 + offset)
    }
}
