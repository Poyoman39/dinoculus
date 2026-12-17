use std::ops::Range;
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Pixels, Window, div, prelude::*, px, rgb};

use crate::review::row_model::estimate_row_height;
use crate::review::{ReviewView, Row};
use crate::theme::Palette;

const SLIDE_DURATION: Duration = Duration::from_millis(180);
const FADE_DROP: f32 = 8.;

pub(super) struct CollapseSlide {
    start: Instant,
    moved: usize,
    shift: Pixels,
    faded: Range<usize>,
}

impl ReviewView {
    pub(super) fn set_file_collapsed_animated(
        &mut self,
        file: usize,
        collapsed: bool,
        cx: &mut Context<Self>,
    ) {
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
        self.set_file_collapsed(file, collapsed, cx);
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

    pub(super) fn advance_collapse_slide(&mut self, window: &Window) {
        match self
            .collapse_slide
            .as_ref()
            .map(|slide| slide.start.elapsed() < SLIDE_DURATION)
        {
            Some(true) => window.request_animation_frame(),
            Some(false) => self.collapse_slide = None,
            None => {}
        }
    }

    fn find_header_bottom(&self, header: usize, file: usize) -> Option<Pixels> {
        let top = self.list_state.logical_scroll_top();
        let viewport = self.list_state.viewport_bounds();
        if header >= top.item_ix {
            self.list_state
                .bounds_for_item(header)
                .filter(|bounds| bounds.top() < viewport.bottom())
                .map(|bounds| bounds.bottom() - viewport.top())
        } else {
            self.rows
                .get(top.item_ix)
                .filter(|row| self.get_owning_file(**row) == file)
                .map(|_| px(estimate_row_height(Row::File(file))))
        }
    }

    fn find_body_end(&self, header: usize) -> usize {
        self.rows
            .iter()
            .skip(header + 1)
            .position(|row| matches!(row, Row::File(_) | Row::Step(_)))
            .map_or(self.rows.len(), |offset| header + 1 + offset)
    }

    fn measure_visible_body(&self, header: usize, header_bottom: Pixels) -> Pixels {
        let viewport = self.list_state.viewport_bounds();
        let first_row = (header + 1).max(self.list_state.logical_scroll_top().item_ix);
        let bottom = (first_row..self.find_body_end(header))
            .map_while(|row| {
                self.list_state
                    .bounds_for_item(row)
                    .filter(|bounds| bounds.top() < viewport.bottom())
            })
            .last()
            .map_or(header_bottom, |bounds| {
                (bounds.bottom() - viewport.top()).min(viewport.size.height)
            });
        (bottom - header_bottom).max(px(0.))
    }

    fn build_expand_slide(&self, header: usize, header_bottom: Pixels) -> CollapseSlide {
        let body_end = self.find_body_end(header);
        let room = (self.list_state.viewport_bounds().size.height - header_bottom).max(px(0.));
        CollapseSlide {
            start: Instant::now(),
            moved: body_end,
            shift: -(self.row_tops[body_end] - self.row_tops[header + 1]).min(room),
            faded: header + 1..body_end,
        }
    }

    pub(super) fn wrap_sliding_row(
        &self,
        row: usize,
        element: AnyElement,
        palette: &Palette,
    ) -> AnyElement {
        let Some(slide) = self.collapse_slide.as_ref() else {
            return element;
        };
        let remaining = (1. - slide.start.elapsed().as_secs_f32() / SLIDE_DURATION.as_secs_f32())
            .max(0.)
            .powi(3);
        if row >= slide.moved {
            div()
                .relative()
                .top(slide.shift * remaining)
                .bg(rgb(palette.card))
                .child(element)
                .into_any_element()
        } else if slide.faded.contains(&row) {
            div()
                .relative()
                .top(px(-FADE_DROP * remaining))
                .opacity(1. - remaining)
                .child(element)
                .into_any_element()
        } else {
            element
        }
    }
}
