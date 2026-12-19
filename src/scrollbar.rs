use std::ops::Range;

use cpui::{Painter, Rect, Sizing, Ui};

use crate::theme;

const INSET: f32 = 4.;
const SCROLLBAR_GAP: f32 = 3.;
const WIDTH: f32 = 6.;
const MIN_MARK: f32 = 2.;
pub const SCROLLBAR_GUTTER: f32 = SCROLLBAR_GAP + WIDTH + SCROLLBAR_GAP;

pub fn show_scrollbar_marks(ui: &mut Ui<'_>, marks: &[(Range<f32>, u32)]) {
    if marks.is_empty() {
        return;
    }
    ui.row()
        .absolute()
        .top(INSET)
        .bottom(INSET)
        .right(SCROLLBAR_GAP)
        .w(WIDTH)
        .children(|ui| {
            ui.canvas(Sizing::FILL, Sizing::FILL)
                .pointer_events_none()
                .paint(|painter| paint_marks(painter, marks));
        });
}

fn paint_marks(painter: &mut Painter<'_>, marks: &[(Range<f32>, u32)]) {
    let (width, height) = painter.size();
    let slots = (height / MIN_MARK).max(0.).floor();
    let slot_count = slots as usize;
    let buckets = marks
        .iter()
        .fold(vec![None; slot_count], |mut buckets, (span, color)| {
            let start = ((span.start * slots) as usize).min(slot_count);
            let end = ((span.end * slots).ceil() as usize)
                .max(start + 1)
                .min(slot_count);
            buckets[start..end].fill(Some(*color));
            buckets
        });
    let runs = buckets
        .chunk_by(|left, right| left == right)
        .scan(0., |start, run| {
            let run_start = *start;
            *start += run.len() as f32;
            Some((run_start, run.len() as f32, run[0]))
        });
    for (start, length, color) in runs {
        if let Some(color) = color {
            painter.rect(
                Rect::new(0., start / slots * height, width, length / slots * height),
                theme::rgba(color),
            );
        }
    }
}
