use gpui::{
    AnyElement, Context, IntoElement, ParentElement, Styled, div, prelude::*, px, rgb, rgba,
};

use crate::review::{ReviewView, Row};
use crate::theme::Palette;

#[derive(Clone, Copy, PartialEq)]
enum DimMode {
    Off,
    CommentedFiles,
    AllFiles,
}

const DIM_MODES: [(DimMode, &str, f32); 3] = [
    (DimMode::Off, "Off", 2.),
    (DimMode::CommentedFiles, "Commented files only", 10.),
    (DimMode::AllFiles, "All files", 18.),
];

const KNOB_COLOR: u32 = 0xffffff;

const DIM_OPACITY: f32 = 0.2;

#[derive(Clone, Copy, PartialEq)]
pub struct Dimming {
    mode: DimMode,
    hovered_row: Option<usize>,
}

impl Default for Dimming {
    fn default() -> Self {
        Dimming {
            mode: DimMode::CommentedFiles,
            hovered_row: None,
        }
    }
}

impl ReviewView {
    pub fn cycle_dim(&mut self, cx: &mut Context<Self>) {
        self.dimming = Dimming {
            mode: DIM_MODES[(self.dimming.mode as usize + 1) % DIM_MODES.len()].0,
            ..self.dimming
        };
        cx.notify()
    }

    pub fn wrap_dimmed_row(
        &self,
        row: usize,
        element: AnyElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind = self.rows.get(row).copied();
        let file = get_revealing_file(kind);
        let is_code = matches!(
            kind,
            Some(Row::Hunk(..) | Row::Line(_) | Row::Expanded(..) | Row::Tail(_))
        );
        let dimmed = is_code
            && file != self.get_revealed_file()
            && file.is_some_and(|file| match self.dimming.mode {
                DimMode::Off => false,
                DimMode::AllFiles => true,
                DimMode::CommentedFiles => self.has_comments(file),
            });
        div()
            .id(("dim-row", row))
            .w_full()
            .when(dimmed, |wrapper| wrapper.opacity(DIM_OPACITY))
            .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                view.set_hovered_row(row, *hovered, cx)
            }))
            .child(element)
            .into_any_element()
    }

    fn set_hovered_row(&mut self, row: usize, hovered: bool, cx: &mut Context<Self>) {
        let previous_file = self.get_revealed_file();
        self.dimming = Dimming {
            hovered_row: match (hovered, self.dimming.hovered_row) {
                (true, _) => Some(row),
                (false, Some(current)) if current == row => None,
                (false, current) => current,
            },
            ..self.dimming
        };
        if self.get_revealed_file() != previous_file {
            cx.notify()
        }
    }

    fn get_revealed_file(&self) -> Option<usize> {
        self.dimming
            .hovered_row
            .and_then(|row| get_revealing_file(self.rows.get(row).copied()))
    }

    fn has_comments(&self, file: usize) -> bool {
        self.comments.keys().any(|anchor| anchor.file == file)
            || self.threads.iter().any(|placed| placed.file == Some(file))
    }

    pub fn render_dim_switch(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let accent = self.review.mode.colors(palette).accent;
        let (_, name, knob_left) = DIM_MODES[self.dimming.mode as usize];
        let track = match self.dimming.mode {
            DimMode::Off => rgba(palette.button_divider << 8 | 0xff),
            DimMode::CommentedFiles => rgba(accent << 8 | 0x80),
            DimMode::AllFiles => rgba(accent << 8 | 0xff),
        };
        div()
            .absolute()
            .left(px(12.))
            .bottom(px(12.))
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("dim-switch")
                    .relative()
                    .flex_none()
                    .w(px(36.))
                    .h(px(20.))
                    .rounded_full()
                    .bg(track)
                    .cursor_pointer()
                    .on_click(cx.listener(|view, _, _, cx| view.cycle_dim(cx)))
                    .child(
                        div()
                            .absolute()
                            .top(px(2.))
                            .left(px(knob_left))
                            .size(px(16.))
                            .rounded_full()
                            .bg(rgb(KNOB_COLOR)),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(palette.text_muted))
                    .child(format!("Dim code: {name}")),
            )
    }
}

fn get_revealing_file(row: Option<Row>) -> Option<usize> {
    match row? {
        Row::File(file)
        | Row::Preview(file)
        | Row::Hunk(file, _)
        | Row::Expanded(file, ..)
        | Row::Tail(file) => Some(file),
        Row::Line(anchor) => Some(anchor.file),
        Row::Thread(_) | Row::Comment(_) | Row::Editor => None,
    }
}
