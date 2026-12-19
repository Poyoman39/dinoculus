use std::ops::Range;

use cpui::Ui;

const SCROLLBAR_GAP: f32 = 3.;
const WIDTH: f32 = 6.;
const MIN_MARK: f32 = 2.;
pub const SCROLLBAR_GUTTER: f32 = SCROLLBAR_GAP + WIDTH + SCROLLBAR_GAP;

pub fn show_scrollbar_marks(ui: &mut Ui<'_>, marks: &[(Range<f32>, u32)]) {
    if !marks.is_empty() {
        ui.text(format_args!("{} marks", marks.len()));
    }
}
