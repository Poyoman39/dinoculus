use std::cmp::Reverse;
use std::ops::Range;

use gpui::{
    App, Context, Div, Entity, Focusable, HighlightStyle, IntoElement, KeyBinding, ParentElement,
    ScrollHandle, Styled, StyledText, Subscription, Window, actions, div, prelude::*, px, rgb,
};
use gpui_component::input::{Escape, InputEvent, InputState, MoveDown, MoveUp};
use gpui_component::{Icon, TITLE_BAR_HEIGHT};
use nucleo_matcher::pattern::{CaseMatching, Normalization, Pattern};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use crate::diff::FileDiff;
use crate::file_icons::get_file_icon;
use crate::review::{ReviewView, render_input};
use crate::theme::{self, Palette};
use crate::window_chrome;

actions!(file_finder, [ToggleFileFinder]);

const CARD_WIDTH: f32 = 560.;
const CARD_TOP: f32 = theme::TITLEBAR_HEIGHT + 4.;
const LIST_MAX_HEIGHT: f32 = 360.;

pub fn bind_file_finder_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-p", ToggleFileFinder, None),
        KeyBinding::new("cmd-p", ToggleFileFinder, Some("Input")),
    ]);
}

struct FileMatch {
    file: usize,
    score: u32,
    indices: Vec<u32>,
}

pub(super) struct FileFinder {
    input: Entity<InputState>,
    visible: bool,
    matches: Vec<FileMatch>,
    selected: usize,
    scroll_handle: ScrollHandle,
    _subscription: Subscription,
}

impl FileFinder {
    pub fn new(window: &mut Window, cx: &mut Context<ReviewView>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search files"));
        let subscription = cx.subscribe_in(
            &input,
            window,
            |view: &mut ReviewView, _, event, window, cx| match event {
                InputEvent::Change => view.refresh_file_matches(cx),
                InputEvent::PressEnter {
                    secondary: false,
                    shift: false,
                } => view.open_selected_file(window, cx),
                _ => {}
            },
        );
        Self {
            input,
            visible: false,
            matches: Vec::new(),
            selected: 0,
            scroll_handle: ScrollHandle::new(),
            _subscription: subscription,
        }
    }
}

impl ReviewView {
    fn toggle_file_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.file_finder.visible {
            self.close_file_finder(window, cx);
            return;
        }
        self.file_finder.visible = true;
        self.file_finder
            .input
            .update(cx, |input, cx| input.set_value("", window, cx));
        window.focus(&self.file_finder.input.read(cx).focus_handle(cx), cx);
        self.refresh_file_matches(cx);
    }

    fn close_file_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.file_finder.visible = false;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn refresh_file_matches(&mut self, cx: &mut Context<Self>) {
        if !self.file_finder.visible {
            return;
        }
        self.file_finder.matches =
            find_file_matches(&self.review.files, &self.file_finder.input.read(cx).value());
        self.file_finder.selected = 0;
        self.file_finder.scroll_handle.scroll_to_item(0);
        cx.notify();
    }

    fn step_file_selection(&mut self, forward: bool, cx: &mut Context<Self>) {
        let last = self.file_finder.matches.len().saturating_sub(1);
        self.file_finder.selected = if forward {
            (self.file_finder.selected + 1).min(last)
        } else {
            self.file_finder.selected.saturating_sub(1)
        };
        self.file_finder
            .scroll_handle
            .scroll_to_item(self.file_finder.selected);
        cx.notify();
    }

    fn open_selected_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(file) = self
            .file_finder
            .matches
            .get(self.file_finder.selected)
            .map(|found| found.file)
        {
            self.open_found_file(file, window, cx);
        }
    }

    fn open_found_file(&mut self, file: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.close_file_finder(window, cx);
        self.reveal_file(file, cx);
    }

    pub(super) fn render_file_finder(
        &self,
        window: &Window,
        palette: &'static Palette,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.file_finder.visible {
            return None;
        }
        let card_top = if window_chrome::is_client_decorated(window) {
            f32::from(window_chrome::CUSTOM_TITLE_BAR_HEIGHT) + 4.
        } else if cfg!(target_os = "linux") {
            f32::from(TITLE_BAR_HEIGHT) + 4.
        } else {
            CARD_TOP
        };
        let no_matches = self.file_finder.matches.is_empty();
        let rows: Vec<_> = self
            .file_finder
            .matches
            .iter()
            .enumerate()
            .filter_map(|(index, found)| {
                self.review
                    .files
                    .get(found.file)
                    .map(|diff| (index, found, diff))
            })
            .map(|(index, found, diff)| {
                let file = found.file;
                let selected = index == self.file_finder.selected;
                let (icon, color) = get_file_icon(&diff.path);
                div()
                    .id(("file-finder-row", index))
                    .px_2()
                    .py_0p5()
                    .rounded(px(6.))
                    .flex()
                    .items_center()
                    .gap_1p5()
                    .when(selected, |row| row.bg(rgb(palette.pill_selected)))
                    .when(!selected, |row| {
                        row.hover(|row| row.bg(rgb(palette.pill_hover)))
                    })
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.open_found_file(file, window, cx)
                    }))
                    .child(
                        Icon::empty()
                            .path(icon)
                            .flex_none()
                            .size(px(13.))
                            .text_color(rgb(color)),
                    )
                    .child(div().flex_1().min_w_0().truncate().child(
                        StyledText::new(diff.path.clone()).with_highlights(build_highlights(
                            &diff.path,
                            &found.indices,
                            palette.accent,
                        )),
                    ))
            })
            .collect();
        Some(
            div()
                .id("file-finder")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .flex_col()
                .items_center()
                .pt(px(card_top))
                .on_click(cx.listener(|view, _, window, cx| view.close_file_finder(window, cx)))
                .child(
                    div()
                        .id("file-finder-card")
                        .occlude()
                        .w(px(CARD_WIDTH))
                        .flex()
                        .flex_col()
                        .rounded(px(theme::CARD_RADIUS))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.card))
                        .overflow_hidden()
                        .capture_action(cx.listener(|view, _: &MoveUp, _, cx| {
                            cx.stop_propagation();
                            view.step_file_selection(false, cx)
                        }))
                        .capture_action(cx.listener(|view, _: &MoveDown, _, cx| {
                            cx.stop_propagation();
                            view.step_file_selection(true, cx)
                        }))
                        .on_action(cx.listener(|view, _: &Escape, window, cx| {
                            view.close_file_finder(window, cx)
                        }))
                        .child(
                            div()
                                .p_1()
                                .border_b_1()
                                .border_color(rgb(palette.border_muted))
                                .child(render_input(&self.file_finder.input)),
                        )
                        .when(no_matches, |card| {
                            card.child(
                                div()
                                    .px_3()
                                    .py_2()
                                    .text_color(rgb(palette.text_muted))
                                    .child("No matching files"),
                            )
                        })
                        .when(!no_matches, |card| {
                            card.child(
                                div()
                                    .id("file-finder-results")
                                    .max_h(px(LIST_MAX_HEIGHT))
                                    .overflow_y_scroll()
                                    .track_scroll(&self.file_finder.scroll_handle)
                                    .p_0p5()
                                    .children(rows),
                            )
                        }),
                ),
        )
    }

    pub(super) fn bind_file_finder_actions(root: Div, cx: &mut Context<Self>) -> Div {
        root.on_action(
            cx.listener(|view, _: &ToggleFileFinder, window, cx| {
                view.toggle_file_finder(window, cx)
            }),
        )
    }
}

fn find_file_matches(files: &[FileDiff], query: &str) -> Vec<FileMatch> {
    let pattern = Pattern::parse(query, CaseMatching::Smart, Normalization::Smart);
    let mut matcher = Matcher::new(Config::DEFAULT.match_paths());
    let mut matches: Vec<FileMatch> = files
        .iter()
        .enumerate()
        .filter_map(|(file, diff)| {
            let chars: Vec<char> = if diff.path.is_ascii() {
                Vec::new()
            } else {
                diff.path.chars().collect()
            };
            let haystack = if diff.path.is_ascii() {
                Utf32Str::Ascii(diff.path.as_bytes())
            } else {
                Utf32Str::Unicode(&chars)
            };
            let mut indices = Vec::new();
            let score = pattern.indices(haystack, &mut matcher, &mut indices)?;
            indices.sort_unstable();
            indices.dedup();
            Some(FileMatch {
                file,
                score,
                indices,
            })
        })
        .collect();
    matches.sort_by_key(|found| Reverse(found.score));
    matches
}

fn build_highlights(
    path: &str,
    indices: &[u32],
    color: u32,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let style = HighlightStyle {
        color: Some(rgb(color).into()),
        ..HighlightStyle::default()
    };
    path.char_indices()
        .enumerate()
        .filter(|(index, _)| {
            u32::try_from(*index).is_ok_and(|index| indices.binary_search(&index).is_ok())
        })
        .map(|(_, (start, character))| (start..start + character.len_utf8(), style))
        .collect()
}
