use cpui::Ui;

use crate::diff::{FileDiff, LineRef, Side, find_file_index, find_line};
use crate::load::Thread;
use crate::review::comments::{SUGGESTION_FENCE, get_original_text};
use crate::review::{FocusTarget, ReplyBox, ReviewView};

pub struct PlacedThread {
    pub thread: Thread,
    pub(super) file: Option<usize>,
    pub(super) anchor: Option<LineRef>,
    original: Option<String>,
}

impl PlacedThread {
    pub(super) fn get_original(&self, body: &str) -> Option<String> {
        body.contains(SUGGESTION_FENCE)
            .then(|| self.original.clone())
            .flatten()
    }
}

impl ReplyBox {
    pub(super) fn get_text(&self, inline: bool) -> &str {
        if inline { &self.inline } else { &self.panel }
    }

    pub(super) fn get_text_mut(&mut self, inline: bool) -> &mut String {
        if inline {
            &mut self.inline
        } else {
            &mut self.panel
        }
    }
}

impl ReviewView {
    pub(super) fn get_reply_text_mut(
        &mut self,
        thread: usize,
        inline: bool,
    ) -> Option<&mut String> {
        let id = self.threads.get(thread)?.thread.id.clone();
        Some(self.reply_boxes.entry(id).or_default().get_text_mut(inline))
    }

    pub(super) fn edit_reply(&mut self, thread: usize, inline: bool) {
        let Some(placed) = self.threads.get(thread) else {
            return;
        };
        let id = placed.thread.id.clone();
        let body = self.replies.remove(&id).unwrap_or_default();
        *self
            .reply_boxes
            .entry(id.clone())
            .or_default()
            .get_text_mut(inline) = body;
        self.focus_request = Some(FocusTarget::Reply { thread: id, inline });
        self.save_drafts();
    }

    pub(super) fn delete_reply(&mut self, thread: usize) {
        let Some(placed) = self.threads.get(thread) else {
            return;
        };
        self.replies.remove(&placed.thread.id);
        self.save_drafts();
    }

    pub(super) fn toggle_resolve(&mut self, thread_id: &str) {
        if !self.resolves.remove(thread_id) {
            self.resolves.insert(thread_id.to_string());
        }
        self.save_drafts();
    }

    pub(super) fn save_reply(&mut self, thread: usize, inline: bool) {
        let Some(placed) = self.threads.get(thread) else {
            return;
        };
        let id = placed.thread.id.clone();
        let reply = self.reply_boxes.entry(id.clone()).or_default();
        let body = reply.get_text(inline).trim().to_string();
        if body.is_empty() {
            return;
        }
        reply.get_text_mut(inline).clear();
        self.replies.insert(id, body);
        self.save_drafts();
    }

    pub(super) fn cancel_reply(&mut self, thread: usize, inline: bool) {
        if let Some(text) = self.get_reply_text_mut(thread, inline) {
            text.clear();
        }
        self.save_drafts();
    }
}

pub(super) fn show_reply_box(view: &mut ReviewView, ui: &mut Ui<'_>, thread: usize, inline: bool) {
    if let Some(text) = view.get_reply_text_mut(thread, inline) {
        ui.text_input(text).placeholder("Reply");
    }
}

pub(super) fn place_threads(files: &[FileDiff], threads: Vec<Thread>) -> Vec<PlacedThread> {
    let mut placed: Vec<PlacedThread> = threads
        .into_iter()
        .map(|thread| {
            let file = find_file_index(files, &thread.path);
            let anchor = file
                .zip(thread.line)
                .and_then(|(file, line)| find_line(files, file, thread.side, line));
            let original = find_original(files, &thread, anchor);
            PlacedThread {
                thread,
                file,
                anchor,
                original,
            }
        })
        .collect();
    placed.sort_by(|a, b| get_thread_order(a).cmp(&get_thread_order(b)));
    placed
}

fn find_original(files: &[FileDiff], thread: &Thread, anchor: Option<LineRef>) -> Option<String> {
    let anchor = anchor.filter(|_| thread.side == Side::Right)?;
    let start = thread.start_line.map_or(Some(anchor), |line| {
        find_line(files, anchor.file, Side::Right, line)
    })?;
    (start.hunk == anchor.hunk && start.line <= anchor.line)
        .then(|| get_original_text(files, start, anchor))
        .flatten()
}

fn get_thread_order(placed: &PlacedThread) -> (usize, &str, Option<LineRef>) {
    (
        placed.file.unwrap_or(usize::MAX),
        &placed.thread.path,
        placed.anchor,
    )
}
