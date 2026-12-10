use gpui::{App, Context, KeyBinding, Window, actions};

use crate::review::{LineRef, ReviewView, Row};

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
        StartAttention,
        Copy,
        OpenSettings,
        CloseSettings,
    ]
);

pub const KEY_CONTEXT: &str = "Review";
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
        KeyBinding::new("cmd-enter", OpenSubmit, Some(BINDING_CONTEXT)),
        KeyBinding::new("a", StartAttention, Some(BINDING_CONTEXT)),
        KeyBinding::new("cmd-c", Copy, Some(BINDING_CONTEXT)),
        KeyBinding::new("cmd-,", OpenSettings, Some(BINDING_CONTEXT)),
        KeyBinding::new("escape", CloseSettings, Some(BINDING_CONTEXT)),
    ]);
}

#[derive(Clone, Copy)]
pub enum Step {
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
    pub fn select_next(&mut self, step: Step, cx: &mut Context<Self>) {
        let start = self.cursor_row().map_or_else(
            || self.list_state.logical_scroll_top().item_ix,
            |row| row + 1,
        );
        let found = self
            .rows
            .iter()
            .skip(start)
            .find_map(|row| line_anchor(row).filter(|anchor| step.stops_at(*anchor)));
        self.move_cursor(found, cx);
    }

    pub fn select_previous(&mut self, step: Step, cx: &mut Context<Self>) {
        let end = self
            .cursor_row()
            .unwrap_or_else(|| self.list_state.logical_scroll_top().item_ix);
        let found = self
            .rows
            .iter()
            .take(end)
            .rev()
            .find_map(|row| line_anchor(row).filter(|anchor| step.stops_at(*anchor)));
        self.move_cursor(found, cx);
    }

    pub fn comment_line(&mut self, anchor: LineRef, window: &mut Window, cx: &mut Context<Self>) {
        self.cursor = Some(anchor);
        self.open_editor(anchor, window, cx);
        cx.notify();
    }

    pub fn comment_cursor_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(anchor) = self.cursor.filter(|_| self.cursor_row().is_some()) {
            self.open_editor(anchor, window, cx);
        }
    }

    pub fn toggle_cursor_file_viewed(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self
            .cursor
            .map(|cursor| cursor.file)
            .or_else(|| self.top_file())
        else {
            return;
        };
        self.toggle_file_viewed(file, cx);
        if self.viewed_files.contains(&self.review.files[file].path) {
            let next = self
                .rows
                .iter()
                .skip_while(|row| **row != Row::File(file))
                .find_map(line_anchor);
            self.move_cursor(next, cx);
        }
    }

    fn cursor_row(&self) -> Option<usize> {
        let cursor = self.cursor?;
        self.rows.iter().position(|row| *row == Row::Line(cursor))
    }

    fn move_cursor(&mut self, anchor: Option<LineRef>, cx: &mut Context<Self>) {
        if let Some(anchor) = anchor {
            self.cursor = Some(anchor);
            self.scroll_to_line(anchor, cx);
            cx.notify();
        }
    }
}

pub fn line_anchor(row: &Row) -> Option<LineRef> {
    match row {
        Row::Line(anchor) => Some(*anchor),
        _ => None,
    }
}
