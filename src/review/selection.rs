use std::ops::{Range, RangeInclusive};

use gpui::{ClipboardItem, Window, prelude::*};

use crate::diff::LineRef;
use crate::review::{ReviewView, get_line_anchor};

#[derive(Clone, Copy)]
pub(super) struct Selection {
    origin: LineRef,
    end: LineRef,
    from_plus: bool,
}

impl Selection {
    fn order(self) -> RangeInclusive<LineRef> {
        self.origin.min(self.end)..=self.origin.max(self.end)
    }
}

#[derive(Clone, Copy)]
pub(super) struct TextSelection {
    origin: (LineRef, usize),
    head: (LineRef, usize),
    dragging: bool,
}

impl TextSelection {
    fn order(self) -> ((LineRef, usize), (LineRef, usize)) {
        (self.origin.min(self.head), self.origin.max(self.head))
    }
}

impl ReviewView {
    pub(super) fn start_selection(
        &mut self,
        anchor: LineRef,
        from_plus: bool,
        cx: &mut Context<Self>,
    ) {
        self.selection = Some(Selection {
            origin: anchor,
            end: anchor,
            from_plus,
        });
        self.text_selection = None;
        cx.notify();
    }

    pub(super) fn start_text_selection(
        &mut self,
        anchor: LineRef,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        self.cursor = Some(anchor);
        self.text_selection = Some(TextSelection {
            origin: (anchor, index),
            head: (anchor, index),
            dragging: true,
        });
        cx.notify();
    }

    pub(super) fn select_word(&mut self, anchor: LineRef, index: usize, cx: &mut Context<Self>) {
        let word = find_word_range(&self.get_diff_line(anchor).text, index).unwrap_or(index..index);
        self.cursor = Some(anchor);
        self.text_selection = Some(TextSelection {
            origin: (anchor, word.start),
            head: (anchor, word.end),
            dragging: false,
        });
        cx.notify();
    }

    pub(super) fn drag_over_line(&mut self, anchor: LineRef, index: usize, cx: &mut Context<Self>) {
        if self.selection.is_some() {
            self.extend_selection(anchor, cx);
        } else if let Some(selection) = self
            .text_selection
            .as_mut()
            .filter(|selection| selection.dragging && selection.head != (anchor, index))
        {
            selection.head = (anchor, index);
            cx.notify();
        }
    }

    pub(super) fn release_text_selection(&mut self) {
        if let Some(selection) = self.text_selection.as_mut() {
            selection.dragging = false;
        }
    }

    pub(super) fn find_selected_range(&self, anchor: LineRef) -> Option<Range<usize>> {
        let ((start, from), (end, to)) = self.text_selection?.order();
        (start..=end).contains(&anchor).then(|| {
            let first = if anchor == start { from } else { 0 };
            let last = if anchor == end {
                to
            } else {
                self.get_diff_line(anchor).text.len()
            };
            first..last
        })
    }

    pub(super) fn find_selected_text(&self) -> Option<String> {
        let text = self
            .rows
            .iter()
            .filter_map(get_line_anchor)
            .filter_map(|anchor| {
                self.find_selected_range(anchor).map(|range| {
                    self.get_diff_line(anchor)
                        .text
                        .get(range)
                        .unwrap_or_default()
                })
            })
            .collect::<Vec<_>>()
            .join("\n");
        Some(text).filter(|text| !text.is_empty())
    }

    pub(super) fn copy_selected_text(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.find_selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    fn extend_selection(&mut self, anchor: LineRef, cx: &mut Context<Self>) {
        if let Some(selection) = self.selection.as_mut().filter(|selection| {
            selection.end != anchor
                && selection.origin.file == anchor.file
                && selection.origin.hunk == anchor.hunk
        }) {
            selection.end = anchor;
            cx.notify();
        }
    }

    pub(super) fn finish_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(selection) = self.selection.take() else {
            return;
        };
        let (start, anchor) = selection.order().into_inner();
        if start == anchor {
            if selection.from_plus {
                self.comment_line(anchor, window, cx);
            }
        } else {
            let existing = self
                .comments
                .get(&anchor)
                .map(|comment| comment.body.clone())
                .unwrap_or_default();
            self.cursor = Some(anchor);
            self.show_comment_editor(start, anchor, &existing, window, cx);
        }
    }

    pub(super) fn cancel_selection(&mut self, cx: &mut Context<Self>) {
        if self.selection.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn find_selected_lines(&self) -> Option<RangeInclusive<LineRef>> {
        self.selection.map(Selection::order).or_else(|| {
            self.editor
                .as_ref()
                .map(|editor| editor.start..=editor.anchor)
        })
    }
}

pub(super) fn find_word_range(text: &str, index: usize) -> Option<Range<usize>> {
    let is_word = |character: char| character.is_alphanumeric() || character == '_';
    let start = text[..index]
        .char_indices()
        .rev()
        .take_while(|(_, character)| is_word(*character))
        .last()
        .map_or(index, |(position, _)| position);
    let end = text[index..]
        .find(|character: char| !is_word(character))
        .map_or(text.len(), |offset| index + offset);
    Some(start..end).filter(|range| !range.is_empty())
}
