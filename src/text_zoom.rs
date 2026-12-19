use std::cmp::Ordering;

use gpui::{Pixels, ScrollWheelEvent, px};

use crate::settings::{FontSize, get_font_size};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoomDirection {
    In,
    Out,
}

pub fn current() -> FontSize {
    get_font_size()
}

pub fn scale(base: f32) -> f32 {
    current().scale(base)
}

pub fn scaled_px(base: f32) -> Pixels {
    px(scale(base))
}

pub fn zoom(current: FontSize, direction: ZoomDirection) -> FontSize {
    let value = i64::from(current.get());
    match direction {
        ZoomDirection::In => FontSize::new(value + 1),
        ZoomDirection::Out => FontSize::new(value - 1),
    }
}

pub const SCROLL_STEP_PIXELS: f32 = 20.;

#[derive(Default)]
pub struct ScrollZoom {
    remainder: f32,
}

impl ScrollZoom {
    pub fn direction(&mut self, delta_y: f32) -> Option<ZoomDirection> {
        if !delta_y.is_finite() || delta_y == 0. {
            self.reset();
            return None;
        }
        if self.remainder != 0. && self.remainder.signum() != delta_y.signum() {
            self.reset();
        }
        self.remainder += delta_y;
        if self.remainder.abs() < SCROLL_STEP_PIXELS {
            return None;
        }
        let direction = scroll_direction(self.remainder, true);
        self.reset();
        direction
    }

    pub fn reset(&mut self) {
        self.remainder = 0.;
    }
}

pub fn scroll_direction(delta_y: f32, secondary: bool) -> Option<ZoomDirection> {
    match (secondary, delta_y.partial_cmp(&0.)) {
        (true, Some(Ordering::Greater)) => Some(ZoomDirection::In),
        (true, Some(Ordering::Less)) => Some(ZoomDirection::Out),
        _ => None,
    }
}

pub fn scroll_delta(event: &ScrollWheelEvent) -> Option<f32> {
    if !event.modifiers.secondary() {
        return None;
    }
    let delta = event.delta.pixel_delta(px(20.));
    let delta_y = f32::from(delta.y);
    scroll_direction(delta_y, true).map(|_| delta_y)
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, ScrollDelta, point};

    use super::*;
    use crate::settings::{DEFAULT_FONT_SIZE, MAX_FONT_SIZE, MIN_FONT_SIZE};

    #[test]
    fn zoom_steps_in_and_out_from_the_same_value() {
        let current = FontSize::new(DEFAULT_FONT_SIZE);
        let enlarged = zoom(current, ZoomDirection::In);
        assert_eq!(enlarged, FontSize::new(DEFAULT_FONT_SIZE + 1));
        assert_eq!(zoom(enlarged, ZoomDirection::Out), current);
        assert_eq!(
            zoom(current, ZoomDirection::Out),
            FontSize::new(DEFAULT_FONT_SIZE - 1)
        );
    }

    #[test]
    fn zoom_clamps_to_the_shared_limits() {
        assert_eq!(
            zoom(FontSize::new(MAX_FONT_SIZE), ZoomDirection::In),
            FontSize::new(MAX_FONT_SIZE)
        );
        assert_eq!(
            zoom(FontSize::new(MIN_FONT_SIZE), ZoomDirection::Out),
            FontSize::new(MIN_FONT_SIZE)
        );
        assert_eq!(FontSize::new(-10), FontSize::new(MIN_FONT_SIZE));
        assert_eq!(FontSize::new(1000), FontSize::new(MAX_FONT_SIZE));
    }

    #[test]
    fn default_font_size_preserves_all_legacy_sizes() {
        for base in [
            8., 9., 10., 11., 12., 12.5, 13., 14., 15., 16., 20., 52., 80.,
        ] {
            assert_eq!(FontSize::default().scale(base), base);
        }
    }

    #[test]
    fn font_size_scales_text_and_row_metrics_together() {
        assert_eq!(FontSize::new(DEFAULT_FONT_SIZE * 2).scale(20.), 40.);
        assert_eq!(FontSize::new(DEFAULT_FONT_SIZE * 2).scale(52.), 104.);
    }

    fn scroll_event(x: f32, y: f32, secondary: bool) -> ScrollWheelEvent {
        ScrollWheelEvent {
            delta: ScrollDelta::Lines(point(x, y)),
            modifiers: if secondary {
                Modifiers::secondary_key()
            } else {
                Modifiers::none()
            },
            ..Default::default()
        }
    }

    fn event_direction(event: &ScrollWheelEvent) -> Option<ZoomDirection> {
        scroll_delta(event).and_then(|delta| scroll_direction(delta, true))
    }

    #[test]
    fn secondary_scroll_up_and_down_map_to_zoom_in_and_out() {
        assert_eq!(
            event_direction(&scroll_event(0., 1., true)),
            Some(ZoomDirection::In)
        );
        assert_eq!(
            event_direction(&scroll_event(0., -1., true)),
            Some(ZoomDirection::Out)
        );
    }

    #[test]
    fn scroll_ignores_unmodified_horizontal_zero_and_non_finite_deltas() {
        assert_eq!(scroll_delta(&scroll_event(0., 1., false)), None);
        assert_eq!(scroll_delta(&scroll_event(1., 0., true)), None);
        assert_eq!(scroll_delta(&scroll_event(0., 0., true)), None);
        assert_eq!(scroll_delta(&scroll_event(0., f32::NAN, true)), None);
        assert_eq!(scroll_direction(f32::NAN, true), None);
    }

    #[test]
    fn scroll_accumulates_trackpad_micro_deltas_in_both_directions() {
        let mut scroll = ScrollZoom::default();
        for _ in 0..3 {
            assert_eq!(scroll.direction(5.), None);
        }
        assert_eq!(scroll.direction(5.), Some(ZoomDirection::In));
        for _ in 0..3 {
            assert_eq!(scroll.direction(-5.), None);
        }
        assert_eq!(scroll.direction(-5.), Some(ZoomDirection::Out));
    }

    #[test]
    fn scroll_reversal_and_reset_discard_stale_motion() {
        let mut scroll = ScrollZoom::default();
        assert_eq!(scroll.direction(15.), None);
        assert_eq!(scroll.direction(-5.), None);
        assert_eq!(scroll.direction(-15.), Some(ZoomDirection::Out));

        assert_eq!(scroll.direction(15.), None);
        scroll.reset();
        assert_eq!(scroll.direction(5.), None);
    }
}
