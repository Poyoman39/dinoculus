use std::ops::Range;

use gpui::{App, Context, Div, KeyBinding, Window, actions, prelude::*};
use gpui_component::input::Enter;

use crate::diff::LineRef;
use crate::review::{ReviewView, Row, get_line_anchor};
use crate::theme::Palette;

actions!(
    review,
    [
        SelectNextLine,
        SelectPreviousLine,
        SelectNextHunk,
        SelectPreviousHunk,
        SelectNextFile,
        SelectPreviousFile,
        CommentLine,
        ToggleViewed,
        OpenSubmit,
        CycleDim,
        ToggleAttentionSort,
        CopySelection,
        OpenSettings,
        CloseSettings,
        SuggestChange,
    ]
);

pub(super) const KEY_CONTEXT: &str = "Review";
const BINDING_CONTEXT: &str = "Review && !Input";

pub fn bind_review_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("j", SelectNextLine, Some(BINDING_CONTEXT)),
        KeyBinding::new("down", SelectNextLine, Some(BINDING_CONTEXT)),
        KeyBinding::new("k", SelectPreviousLine, Some(BINDING_CONTEXT)),
        KeyBinding::new("up", SelectPreviousLine, Some(BINDING_CONTEXT)),
        KeyBinding::new("n", SelectNextHunk, Some(BINDING_CONTEXT)),
        KeyBinding::new("shift-n", SelectPreviousHunk, Some(BINDING_CONTEXT)),
        KeyBinding::new("]", SelectNextFile, Some(BINDING_CONTEXT)),
        KeyBinding::new("[", SelectPreviousFile, Some(BINDING_CONTEXT)),
        KeyBinding::new("c", CommentLine, Some(BINDING_CONTEXT)),
        KeyBinding::new("enter", CommentLine, Some(BINDING_CONTEXT)),
        KeyBinding::new("v", ToggleViewed, Some(BINDING_CONTEXT)),
        KeyBinding::new("d", CycleDim, Some(BINDING_CONTEXT)),
        KeyBinding::new("o", ToggleAttentionSort, Some(BINDING_CONTEXT)),
        KeyBinding::new("cmd-enter", OpenSubmit, Some(BINDING_CONTEXT)),
        KeyBinding::new("cmd-c", CopySelection, Some(BINDING_CONTEXT)),
        KeyBinding::new("cmd-,", OpenSettings, Some(BINDING_CONTEXT)),
        KeyBinding::new("escape", CloseSettings, Some(BINDING_CONTEXT)),
        KeyBinding::new("cmd-g", SuggestChange, Some("CommentEditor > Input")),
        KeyBinding::new(
            "shift-enter",
            Enter {
                secondary: false,
                shift: false,
            },
            Some("CommentInput > Input"),
        ),
    ]);
}

#[derive(Clone, Copy)]
enum Step {
    Line,
    Hunk,
    File,
}

impl Step {
    fn stops_at(self, anchor: LineRef) -> bool {
        match self {
            Step::Line => true,
            Step::Hunk => anchor.line == 0,
            Step::File => anchor.hunk == 0 && anchor.line == 0,
        }
    }
}

impl ReviewView {
    fn select_next(&mut self, step: Step, cx: &mut Context<Self>) {
        let start = self.find_cursor_row().map_or_else(
            || self.list_state.logical_scroll_top().item_ix,
            |row| row + 1,
        );
        let found = self
            .rows
            .iter()
            .skip(start)
            .find_map(|row| get_line_anchor(row).filter(|anchor| step.stops_at(*anchor)));
        self.move_cursor(found, cx);
    }

    fn select_previous(&mut self, step: Step, cx: &mut Context<Self>) {
        let end = self
            .find_cursor_row()
            .unwrap_or_else(|| self.list_state.logical_scroll_top().item_ix);
        let found = self
            .rows
            .iter()
            .take(end)
            .rev()
            .find_map(|row| get_line_anchor(row).filter(|anchor| step.stops_at(*anchor)));
        self.move_cursor(found, cx);
    }

    pub(super) fn comment_line(
        &mut self,
        anchor: LineRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.cursor = Some(anchor);
        self.open_comment_editor(anchor, window, cx);
        cx.notify();
    }

    fn comment_cursor_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find_cursor_row().is_none() {
            return;
        }
        if let Some(anchor) = self.cursor {
            self.open_comment_editor(anchor, window, cx);
        }
    }

    fn toggle_cursor_file_viewed(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self
            .cursor
            .map(|cursor| cursor.file)
            .or_else(|| self.get_top_file())
        else {
            return;
        };
        self.toggle_file_viewed(file, cx);
        if self.viewed_files.contains(&self.review.files[file].path) {
            let next = self
                .find_row(Row::File(file))
                .and_then(|header| self.rows[header..].iter().find_map(get_line_anchor));
            self.move_cursor(next, cx);
        }
    }

    fn find_cursor_row(&self) -> Option<usize> {
        self.find_row(Row::Line(self.cursor?))
    }

    pub(super) fn build_cursor_marks(&self, palette: &Palette) -> Vec<(Range<f32>, u32)> {
        self.find_cursor_row()
            .map(|row| (self.get_row_span(row), (palette.accent << 8) | 0xff))
            .into_iter()
            .collect()
    }

    fn move_cursor(&mut self, anchor: Option<LineRef>, cx: &mut Context<Self>) {
        if let Some(anchor) = anchor {
            self.cursor = Some(anchor);
            self.scroll_to_line(anchor, cx);
            cx.notify();
        }
    }

    pub(super) fn bind_review_actions(root: Div, cx: &mut Context<Self>) -> Div {
        root.on_action(
            cx.listener(|view, _: &SelectNextLine, _, cx| view.select_next(Step::Line, cx)),
        )
        .on_action(
            cx.listener(|view, _: &SelectPreviousLine, _, cx| view.select_previous(Step::Line, cx)),
        )
        .on_action(cx.listener(|view, _: &SelectNextHunk, _, cx| view.select_next(Step::Hunk, cx)))
        .on_action(
            cx.listener(|view, _: &SelectPreviousHunk, _, cx| view.select_previous(Step::Hunk, cx)),
        )
        .on_action(cx.listener(|view, _: &SelectNextFile, _, cx| view.select_next(Step::File, cx)))
        .on_action(
            cx.listener(|view, _: &SelectPreviousFile, _, cx| view.select_previous(Step::File, cx)),
        )
        .on_action(
            cx.listener(|view, _: &CommentLine, window, cx| view.comment_cursor_line(window, cx)),
        )
        .on_action(cx.listener(|view, _: &ToggleViewed, _, cx| view.toggle_cursor_file_viewed(cx)))
        .on_action(
            cx.listener(|view, _: &OpenSubmit, window, cx| view.open_submit_modal(window, cx)),
        )
        .on_action(cx.listener(|view, _: &CycleDim, _, cx| view.cycle_dim(cx)))
        .on_action(
            cx.listener(|view, _: &ToggleAttentionSort, _, cx| view.toggle_attention_sort(cx)),
        )
        .on_action(cx.listener(|view, _: &CopySelection, _, cx| view.copy_selected_text(cx)))
        .on_action(
            cx.listener(|view, _: &OpenSettings, window, cx| view.open_settings_modal(window, cx)),
        )
    }
}
