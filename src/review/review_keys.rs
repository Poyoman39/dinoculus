use std::ops::Range;

use cpui::{Action, Keymap, Ui};

use crate::diff::LineRef;
use crate::review::{ReviewView, Row, get_line_anchor};
use crate::search::SearchOption;
use crate::theme::Palette;

cpui::actions! {
    pub enum ReviewCommand {
        SelectNextLine = "select-next-line",
        SelectPreviousLine = "select-previous-line",
        SelectNextHunk = "select-next-hunk",
        SelectPreviousHunk = "select-previous-hunk",
        SelectNextFile = "select-next-file",
        SelectPreviousFile = "select-previous-file",
        CommentLine = "comment-line",
        ToggleViewed = "toggle-viewed",
        OpenSubmit = "open-submit",
        CycleDim = "cycle-dim",
        ToggleAttentionSort = "toggle-attention-sort",
        CopySelection = "copy-selection",
        OpenSettings = "open-settings",
        OpenSearch = "open-search",
        SelectNextMatch = "select-next-match",
        SelectPreviousMatch = "select-previous-match",
        ToggleCaseSensitive = "toggle-case-sensitive",
        ToggleWholeWord = "toggle-whole-word",
        ToggleRegex = "toggle-regex",
        ToggleFileFinder = "toggle-file-finder",
    }
}

pub fn build_keymap() -> Keymap {
    Keymap::new()
        .bind("j", ReviewCommand::SelectNextLine)
        .bind("down", ReviewCommand::SelectNextLine)
        .bind("k", ReviewCommand::SelectPreviousLine)
        .bind("up", ReviewCommand::SelectPreviousLine)
        .bind("n", ReviewCommand::SelectNextHunk)
        .bind("shift-n", ReviewCommand::SelectPreviousHunk)
        .bind("]", ReviewCommand::SelectNextFile)
        .bind("[", ReviewCommand::SelectPreviousFile)
        .bind("c", ReviewCommand::CommentLine)
        .bind("enter", ReviewCommand::CommentLine)
        .bind("v", ReviewCommand::ToggleViewed)
        .bind("d", ReviewCommand::CycleDim)
        .bind("o", ReviewCommand::ToggleAttentionSort)
        .bind("mod-enter", ReviewCommand::OpenSubmit)
        .bind("mod-c", ReviewCommand::CopySelection)
        .bind("mod-,", ReviewCommand::OpenSettings)
        .bind("mod-f", ReviewCommand::OpenSearch)
        .bind("mod-g", ReviewCommand::SelectNextMatch)
        .bind("mod-shift-g", ReviewCommand::SelectPreviousMatch)
        .bind("mod-alt-c", ReviewCommand::ToggleCaseSensitive)
        .bind("mod-alt-w", ReviewCommand::ToggleWholeWord)
        .bind("mod-alt-x", ReviewCommand::ToggleRegex)
        .bind("mod-p", ReviewCommand::ToggleFileFinder)
}

pub(super) fn handle_actions(view: &mut ReviewView, ui: &mut Ui<'_>) {
    if view.submit_modal.is_some() || view.settings_modal.is_some() {
        return;
    }
    let triggered: Vec<ReviewCommand> = ReviewCommand::all()
        .iter()
        .copied()
        .filter(|command| ui.action(*command))
        .collect();
    triggered
        .into_iter()
        .for_each(|command| view.run_command(command, ui));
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
    fn run_command(&mut self, command: ReviewCommand, ui: &mut Ui<'_>) {
        match command {
            ReviewCommand::SelectNextLine => self.select_next(Step::Line),
            ReviewCommand::SelectPreviousLine => self.select_previous(Step::Line),
            ReviewCommand::SelectNextHunk => self.select_next(Step::Hunk),
            ReviewCommand::SelectPreviousHunk => self.select_previous(Step::Hunk),
            ReviewCommand::SelectNextFile => self.select_next(Step::File),
            ReviewCommand::SelectPreviousFile => self.select_previous(Step::File),
            ReviewCommand::CommentLine => self.comment_cursor_line(),
            ReviewCommand::ToggleViewed => self.toggle_cursor_file_viewed(),
            ReviewCommand::OpenSubmit => self.open_submit_modal(),
            ReviewCommand::CycleDim => self.cycle_dim(),
            ReviewCommand::ToggleAttentionSort => self.toggle_attention_sort(),
            ReviewCommand::CopySelection => self.copy_selected_text(ui),
            ReviewCommand::OpenSettings => self.open_settings_modal(),
            ReviewCommand::OpenSearch => self.open_search(self.find_selected_text()),
            ReviewCommand::SelectNextMatch => self.select_next_match(),
            ReviewCommand::SelectPreviousMatch => self.select_previous_match(),
            ReviewCommand::ToggleCaseSensitive => {
                self.toggle_search_option(SearchOption::CaseSensitive)
            }
            ReviewCommand::ToggleWholeWord => self.toggle_search_option(SearchOption::WholeWord),
            ReviewCommand::ToggleRegex => self.toggle_search_option(SearchOption::Regex),
            ReviewCommand::ToggleFileFinder => self.toggle_file_finder(),
        }
    }

    fn select_next(&mut self, step: Step) {
        let start = self
            .find_cursor_row()
            .map_or(self.diff_scroll.top, |row| row + 1);
        let found = self
            .rows
            .iter()
            .skip(start)
            .find_map(|row| get_line_anchor(row).filter(|anchor| step.stops_at(*anchor)));
        self.move_cursor(found);
    }

    fn select_previous(&mut self, step: Step) {
        let end = self.find_cursor_row().unwrap_or(self.diff_scroll.top);
        let found = self
            .rows
            .iter()
            .take(end)
            .rev()
            .find_map(|row| get_line_anchor(row).filter(|anchor| step.stops_at(*anchor)));
        self.move_cursor(found);
    }

    pub(super) fn comment_line(&mut self, anchor: LineRef) {
        self.cursor = Some(anchor);
        self.open_comment_editor(anchor);
    }

    fn comment_cursor_line(&mut self) {
        if self.find_cursor_row().is_none() {
            return;
        }
        if let Some(anchor) = self.cursor {
            self.open_comment_editor(anchor);
        }
    }

    fn toggle_cursor_file_viewed(&mut self) {
        let Some(file) = self
            .cursor
            .map(|cursor| cursor.file)
            .or_else(|| self.get_top_file())
        else {
            return;
        };
        self.toggle_file_viewed(file);
        if self.viewed_files.contains(&self.review.files[file].path) {
            let next = self
                .find_row(Row::File(file))
                .and_then(|header| self.rows[header..].iter().find_map(get_line_anchor));
            self.move_cursor(next);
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

    fn move_cursor(&mut self, anchor: Option<LineRef>) {
        if let Some(anchor) = anchor {
            self.cursor = Some(anchor);
            self.scroll_to_line(anchor);
        }
    }
}
