use std::iter::once;

use cpui::Ui;

use crate::diff::{DiffLine, LineRef, Side, get_line_position};
use crate::review::ReviewView;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PanelItem {
    CommentsHeader,
    CommentsEmpty,
    Comment(LineRef),
    ThreadsHeader,
    ThreadsEmpty,
    Thread(usize),
}

#[derive(Default)]
pub(super) struct PanelUi {
    pub(super) reveal_item: Option<usize>,
}

impl ReviewView {
    pub(super) fn reveal_card(&mut self, target: PanelItem) {
        if let Some(index) = self
            .build_panel_items()
            .iter()
            .position(|item| *item == target)
        {
            self.panel_ui.reveal_item = Some(index);
        }
    }

    fn build_panel_items(&self) -> Vec<PanelItem> {
        let comment_items = self.comments.keys().copied().map(PanelItem::Comment);
        let thread_items = (0..self.threads.len()).map(PanelItem::Thread);
        once(PanelItem::CommentsHeader)
            .chain(self.comments.is_empty().then_some(PanelItem::CommentsEmpty))
            .chain(comment_items)
            .chain(once(PanelItem::ThreadsHeader))
            .chain(self.threads.is_empty().then_some(PanelItem::ThreadsEmpty))
            .chain(thread_items)
            .collect()
    }

    fn reveal_thread(&mut self, anchor: Option<LineRef>, file: Option<usize>) {
        if let Some(anchor) = anchor {
            self.pulse_line(anchor);
        } else if let Some(file) = file {
            self.set_file_collapsed(file, false);
            self.reveal_guided_file(file);
        }
    }
}

pub(super) fn show(view: &mut ReviewView, ui: &mut Ui<'_>) {
    ui.text(format_args!("Comments — {}", view.comments.len()));
}

pub(super) fn show_comment_actions(view: &mut ReviewView, ui: &mut Ui<'_>, anchor: LineRef) {
    if ui.button("Delete").small().clicked() {
        view.delete_comment(anchor);
    }
}

fn format_location(path: &str, line: &DiffLine) -> String {
    let (side, number) = get_line_position(line);
    let number = number.unwrap_or_default();
    match side {
        Side::Left => format!("{path}:{number} (removed)"),
        Side::Right => format!("{path}:{number}"),
    }
}
