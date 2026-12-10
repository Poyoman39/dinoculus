use std::collections::HashMap;

use gpui::{Entity, Focusable, Window, prelude::*};
use gpui_component::input::{InputEvent, InputState};

use crate::diff::{FileDiff, LineRef, find_file_index, find_line};
use crate::load::Thread;
use crate::review::{ReviewView, create_comment_input};

pub struct PlacedThread {
    pub thread: Thread,
    pub(super) file: Option<usize>,
    pub(super) anchor: Option<LineRef>,
    pub reply: Entity<InputState>,
    pub inline_reply: Entity<InputState>,
}

impl PlacedThread {
    pub(super) fn get_reply(&self, inline: bool) -> &Entity<InputState> {
        if inline {
            &self.inline_reply
        } else {
            &self.reply
        }
    }
}

impl ReviewView {
    pub(super) fn edit_reply(
        &mut self,
        thread: usize,
        inline: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(placed) = self.threads.get(thread) else {
            return;
        };
        let body = self.replies.remove(&placed.thread.id).unwrap_or_default();
        let input = create_reply_input(&body, window, cx);
        window.focus(&input.read(cx).focus_handle(cx));
        let Some(placed) = self.threads.get_mut(thread) else {
            return;
        };
        let slot = if inline {
            &mut placed.inline_reply
        } else {
            &mut placed.reply
        };
        *slot = input;
        self.remeasure_rows();
        self.save_drafts(cx);
        cx.notify();
    }

    pub(super) fn delete_reply(&mut self, thread: usize, cx: &mut Context<Self>) {
        let Some(placed) = self.threads.get(thread) else {
            return;
        };
        self.replies.remove(&placed.thread.id);
        self.remeasure_rows();
        self.save_drafts(cx);
        cx.notify();
    }

    pub(super) fn toggle_resolve(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        if !self.resolves.remove(thread_id) {
            self.resolves.insert(thread_id.to_string());
        }
        self.remeasure_rows();
        self.save_drafts(cx);
        cx.notify();
    }

    pub(super) fn save_reply(
        &mut self,
        thread: usize,
        inline: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(placed) = self.threads.get(thread) else {
            return;
        };
        let input = placed.get_reply(inline).clone();
        let body = input.read(cx).value().trim().to_string();
        if body.is_empty() {
            return;
        }
        self.replies.insert(placed.thread.id.clone(), body);
        input.update(cx, |input, cx| input.set_value("", window, cx));
        self.remeasure_rows();
        self.save_drafts(cx);
        cx.notify();
    }

    pub(super) fn cancel_reply(
        &mut self,
        thread: usize,
        inline: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(placed) = self.threads.get(thread) else {
            return;
        };
        let input = placed.get_reply(inline).clone();
        input.update(cx, |input, cx| input.set_value("", window, cx));
        self.save_drafts(cx);
    }
}

pub(super) fn create_reply_input(
    content: &str,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> Entity<InputState> {
    let input = create_comment_input("Reply", content, window, cx);
    cx.subscribe(&input, |_, _, event, cx| {
        if matches!(event, InputEvent::Change) {
            cx.notify();
        }
    })
    .detach();
    input
}

pub(super) fn place_threads(
    files: &[FileDiff],
    threads: Vec<Thread>,
    mut previous_replies: HashMap<String, (Entity<InputState>, Entity<InputState>)>,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> Vec<PlacedThread> {
    let mut placed: Vec<PlacedThread> = threads
        .into_iter()
        .map(|thread| {
            let file = find_file_index(files, &thread.path);
            let anchor = file
                .zip(thread.line)
                .and_then(|(file, line)| find_line(files, file, thread.side, line));
            let (reply, inline_reply) = previous_replies.remove(&thread.id).unwrap_or_else(|| {
                (
                    create_reply_input("", window, cx),
                    create_reply_input("", window, cx),
                )
            });
            PlacedThread {
                thread,
                file,
                anchor,
                reply,
                inline_reply,
            }
        })
        .collect();
    placed.sort_by(|a, b| get_thread_order(a).cmp(&get_thread_order(b)));
    placed
}

fn get_thread_order(placed: &PlacedThread) -> (usize, &str, Option<LineRef>) {
    (
        placed.file.unwrap_or(usize::MAX),
        &placed.thread.path,
        placed.anchor,
    )
}
