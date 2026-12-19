use gpui::{
    AnyElement, Context, Focusable, IntoElement, ParentElement, Styled, Window, div, prelude::*,
    px, rgb, rgba,
};

use crate::review::{ReviewView, Row};
use crate::text_zoom::scaled_px;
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
pub(super) struct Dimming {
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
    pub(super) fn cycle_dim(&mut self, cx: &mut Context<Self>) {
        self.dimming = Dimming {
            mode: DIM_MODES[(self.dimming.mode as usize + 1) % DIM_MODES.len()].0,
            ..self.dimming
        };
        cx.notify()
    }

    pub(super) fn wrap_dimmed_row(
        &self,
        row: usize,
        kind: Option<Row>,
        element: AnyElement,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let file = get_row_file(kind);
        let is_code = matches!(
            kind,
            Some(Row::Hunk(..) | Row::Line(_) | Row::Expanded(..) | Row::Tail(_))
        );
        let dimmed = is_code
            && file.is_some_and(|file| match self.dimming.mode {
                DimMode::Off => false,
                DimMode::AllFiles => true,
                DimMode::CommentedFiles => self.has_comments(file),
            })
            && (self.is_comment_hovered() || self.is_comment_focused(window, cx));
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
        let was_comment_hovered = self.is_comment_hovered();
        self.dimming = Dimming {
            hovered_row: match (hovered, self.dimming.hovered_row) {
                (true, _) => Some(row),
                (false, Some(current)) if current == row => None,
                (false, current) => current,
            },
            ..self.dimming
        };
        if self.is_comment_hovered() != was_comment_hovered {
            cx.notify()
        }
    }

    fn is_comment_hovered(&self) -> bool {
        matches!(
            self.dimming
                .hovered_row
                .and_then(|row| self.rows.get(row).copied()),
            Some(Row::Thread(_) | Row::ResolvedThread(_) | Row::Comment(_) | Row::Editor)
        )
    }

    fn is_comment_focused(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.editor
            .iter()
            .map(|editor| &editor.input)
            .chain(self.threads.iter().map(|placed| &placed.inline_reply))
            .any(|input| input.read(cx).focus_handle(cx).contains_focused(window, cx))
    }

    fn has_comments(&self, file: usize) -> bool {
        self.comments.keys().any(|anchor| anchor.file == file)
            || self.threads.iter().any(|placed| {
                !placed.thread.resolved && placed.anchor.is_some_and(|anchor| anchor.file == file)
            })
    }

    pub(super) fn render_dim_switch(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let accent = self.review.mode.get_mode_colors(palette).accent;
        let (_, name, knob_left) = DIM_MODES[self.dimming.mode as usize];
        let track = match self.dimming.mode {
            DimMode::Off => rgb(palette.button_divider),
            DimMode::CommentedFiles => rgba(accent << 8 | 0x80),
            DimMode::AllFiles => rgb(accent),
        };
        div()
            .flex_none()
            .pt_2()
            .pl(px(4.))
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
                    .text_size(scaled_px(12.))
                    .text_color(rgb(palette.text_muted))
                    .child(format!("Dim code: {name}")),
            )
    }
}

fn get_row_file(row: Option<Row>) -> Option<usize> {
    match row? {
        Row::File(file)
        | Row::Preview(file)
        | Row::Hunk(file, _)
        | Row::Expanded(file, ..)
        | Row::Tail(file) => Some(file),
        Row::Line(anchor) => Some(anchor.file),
        Row::UnplacedThreads(file) => Some(file),
        Row::Thread(_) | Row::ResolvedThread(_) | Row::Comment(_) | Row::Editor | Row::Step(_) => {
            None
        }
    }
}
