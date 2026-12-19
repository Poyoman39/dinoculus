use std::ops::Range;
use std::time::{Duration, Instant};

use cpui::Ui;

use crate::review::row_model::estimate_row_height;
use crate::review::{ReviewView, Row};

const SLIDE_DURATION: Duration = Duration::from_millis(180);
const FADE_DROP: f32 = 8.;

pub(super) struct CollapseSlide {
    start: Instant,
    moved: usize,
    shift: f32,
    faded: Range<usize>,
}

pub(super) struct RowSlide {
    pub(super) offset: f32,
    pub(super) opacity: f32,
    pub(super) covers: bool,
}

impl ReviewView {
    pub(super) fn set_file_collapsed_animated(&mut self, file: usize, collapsed: bool) {
        let changed = self.collapsed_files.contains(&self.review.files[file].path) != collapsed;
        let spot = self
            .find_row(Row::File(file))
            .filter(|_| changed)
            .and_then(|header| {
                self.find_header_bottom(header, file)
                    .map(|bottom| (header, bottom))
            });
        let removed = spot
            .filter(|_| collapsed)
            .map(|(header, header_bottom)| self.measure_visible_body(header, header_bottom));
        self.set_file_collapsed(file, collapsed);
        self.collapse_slide = spot.map(|(header, header_bottom)| match removed {
            Some(height) => CollapseSlide {
                start: Instant::now(),
                moved: header + 1,
                shift: height,
                faded: 0..0,
            },
            None => self.build_expand_slide(header, header_bottom),
        });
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

    pub(super) fn get_row_slide(&self, row: usize) -> Option<RowSlide> {
        let slide = self.collapse_slide.as_ref()?;
        let remaining = (1. - slide.start.elapsed().as_secs_f32() / SLIDE_DURATION.as_secs_f32())
            .max(0.)
            .powi(3);
        if row >= slide.moved {
            Some(RowSlide {
                offset: slide.shift * remaining,
                opacity: 1.,
                covers: true,
            })
        } else {
            slide.faded.contains(&row).then(|| RowSlide {
                offset: -FADE_DROP * remaining,
                opacity: 1. - remaining,
                covers: false,
            })
        }
    }

    fn find_header_bottom(&self, header: usize, file: usize) -> Option<f32> {
        let top = self.diff_scroll.top;
        if header >= top {
            self.diff_ui
                .find_laid_row(header)
                .filter(|span| span.start < self.diff_scroll.viewport)
                .map(|span| span.end)
        } else {
            self.rows
                .get(top)
                .filter(|row| self.get_owning_file(**row) == file)
                .map(|_| estimate_row_height(Row::File(file)))
        }
    }

    fn find_body_end(&self, header: usize) -> usize {
        self.rows
            .iter()
            .skip(header + 1)
            .position(|row| matches!(row, Row::File(_) | Row::Step(_)))
            .map_or(self.rows.len(), |offset| header + 1 + offset)
    }

    fn measure_visible_body(&self, header: usize, header_bottom: f32) -> f32 {
        let viewport = self.diff_scroll.viewport;
        let first_row = (header + 1).max(self.diff_scroll.top);
        let bottom = (first_row..self.find_body_end(header))
            .map_while(|row| {
                self.diff_ui
                    .find_laid_row(row)
                    .filter(|span| span.start < viewport)
            })
            .last()
            .map_or(header_bottom, |span| span.end.min(viewport));
        (bottom - header_bottom).max(0.)
    }

    fn build_expand_slide(&self, header: usize, header_bottom: f32) -> CollapseSlide {
        let body_end = self.find_body_end(header);
        let room = (self.diff_scroll.viewport - header_bottom).max(0.);
        CollapseSlide {
            start: Instant::now(),
            moved: body_end,
            shift: -(self.row_tops[body_end] - self.row_tops[header + 1]).min(room),
            faded: header + 1..body_end,
        }
    }
}
