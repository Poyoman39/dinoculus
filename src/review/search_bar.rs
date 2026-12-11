use std::collections::{BTreeSet, HashSet};
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, Context, Div, Entity, Focusable, IntoElement, KeyBinding, ParentElement, Pixels,
    SharedString, Styled, Subscription, Window, actions, div, prelude::*, px, rgb, rgba,
};
use gpui_component::input::{Escape, InputEvent, InputState};

use crate::button::{ButtonSize, render_button};
use crate::review::{ReviewView, Row, get_line_anchor, render_input};
use crate::search::{SearchMatch, SearchOption, find_matches};
use crate::theme::{self, Palette};

actions!(
    search,
    [
        OpenSearch,
        SelectNextMatch,
        SelectPreviousMatch,
        ToggleCaseSensitive,
        ToggleWholeWord,
        ToggleRegex,
    ]
);

pub(super) const KEY_CONTEXT: &str = "SearchBar";
const INPUT_WIDTH: f32 = 320.;
const MARK_BUCKETS: f32 = 1000.;
const OPTION_LABELS: [(SearchOption, &str); 3] = [
    (SearchOption::CaseSensitive, "Aa"),
    (SearchOption::WholeWord, "ab"),
    (SearchOption::Regex, ".*"),
];

pub fn bind_search_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-f", OpenSearch, None),
        KeyBinding::new("cmd-f", OpenSearch, Some("Input")),
        KeyBinding::new("cmd-g", SelectNextMatch, None),
        KeyBinding::new("shift-cmd-g", SelectPreviousMatch, None),
        KeyBinding::new("shift-enter", SelectPreviousMatch, Some(KEY_CONTEXT)),
        KeyBinding::new("alt-cmd-c", ToggleCaseSensitive, None),
        KeyBinding::new("alt-cmd-w", ToggleWholeWord, None),
        KeyBinding::new("alt-cmd-x", ToggleRegex, None),
    ]);
}

pub(super) struct SearchBar {
    input: Entity<InputState>,
    pub(super) visible: bool,
    options: HashSet<SearchOption>,
    pub(super) matches: Vec<SearchMatch>,
    invalid: bool,
    pub(super) current: usize,
    marks: Option<(Rc<[Pixels]>, Vec<Range<f32>>)>,
    _subscription: Subscription,
}

impl SearchBar {
    pub fn new(window: &mut Window, cx: &mut Context<ReviewView>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let subscription =
            cx.subscribe(&input, |view: &mut ReviewView, _, event, cx| match event {
                InputEvent::Change => view.refresh_search(cx),
                InputEvent::PressEnter { secondary: false } => view.select_next_match(cx),
                _ => {}
            });
        Self {
            input,
            visible: false,
            options: HashSet::new(),
            matches: Vec::new(),
            invalid: false,
            current: 0,
            marks: None,
            _subscription: subscription,
        }
    }
}

impl ReviewView {
    pub(super) fn open_search(
        &mut self,
        query: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.search.visible = true;
        if let Some(query) = query.filter(|text| !text.contains('\n')) {
            self.search
                .input
                .update(cx, |input, cx| input.set_value(query, window, cx));
        }
        window.focus(&self.search.input.read(cx).focus_handle(cx));
        self.refresh_search(cx);
    }

    fn select_next_match(&mut self, cx: &mut Context<Self>) {
        self.step_match(true, cx);
    }

    fn select_previous_match(&mut self, cx: &mut Context<Self>) {
        self.step_match(false, cx);
    }

    fn toggle_search_option(&mut self, option: SearchOption, cx: &mut Context<Self>) {
        if !self.search.options.remove(&option) {
            self.search.options.insert(option);
        }
        self.refresh_search(cx);
    }

    pub(super) fn update_search_matches(&mut self, cx: &App) {
        if !self.search.visible {
            return;
        }
        let results = find_matches(
            &self.review.files,
            &self.search.input.read(cx).value(),
            &self.search.options,
        );
        let top = self.list_state.logical_scroll_top().item_ix;
        let first_line = self.rows.iter().skip(top).find_map(get_line_anchor);
        self.search.invalid = results.is_err();
        self.search.matches = results.unwrap_or_default();
        self.search.marks = None;
        self.search.current = first_line
            .map(|anchor| {
                self.search
                    .matches
                    .partition_point(|occurrence| occurrence.anchor < anchor)
            })
            .filter(|index| *index < self.search.matches.len())
            .unwrap_or(0);
    }

    fn close_search(&mut self, cx: &mut Context<Self>) {
        self.search.visible = false;
        self.search.matches = Vec::new();
        self.search.marks = None;
        self.search.invalid = false;
        cx.notify();
    }

    fn refresh_search(&mut self, cx: &mut Context<Self>) {
        self.update_search_matches(cx);
        self.reveal_current_match(cx);
    }

    fn step_match(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.search.matches.len();
        if count == 0 {
            return;
        }
        self.search.current = if forward {
            (self.search.current + 1) % count
        } else {
            (self.search.current + count - 1) % count
        };
        self.reveal_current_match(cx);
    }

    fn reveal_current_match(&mut self, cx: &mut Context<Self>) {
        if let Some(anchor) = self
            .search
            .matches
            .get(self.search.current)
            .map(|occurrence| occurrence.anchor)
        {
            self.scroll_to_line(anchor, cx);
        }
        cx.notify();
    }

    pub(super) fn render_search_bar(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let count = self.search.matches.len();
        let counter: Option<(SharedString, u32)> = if self.search.invalid {
            Some(("Invalid regex".into(), palette.removed_text))
        } else if count > 0 {
            Some((
                format!("{}/{count}", self.search.current + 1).into(),
                palette.text_muted,
            ))
        } else if self.search.input.read(cx).text().len() == 0 {
            None
        } else {
            Some(("No results".into(), palette.text_muted))
        };
        div()
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|view, _: &Escape, _, cx| view.close_search(cx)))
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .py_1p5()
            .border_b_1()
            .border_color(rgb(palette.border_muted))
            .child(
                div()
                    .flex_none()
                    .w(px(INPUT_WIDTH))
                    .mr_1()
                    .child(render_input(&self.search.input)),
            )
            .children(OPTION_LABELS.iter().map(|&(option, label)| {
                render_button(label, ButtonSize::Small, true, palette)
                    .font_family(theme::MONO_FONT)
                    .when(self.search.options.contains(&option), |button| {
                        button
                            .bg(rgba(palette.accent_subtle))
                            .text_color(rgb(palette.accent))
                    })
                    .on_click(
                        cx.listener(move |view, _, _, cx| view.toggle_search_option(option, cx)),
                    )
                    .child(label)
            }))
            .children(counter.map(|(text, color)| {
                div()
                    .ml_1()
                    .text_size(px(12.))
                    .text_color(rgb(color))
                    .child(text)
            }))
    }

    pub(super) fn build_search_marks(&self, palette: &Palette) -> Vec<(Range<f32>, u32)> {
        if self.search.matches.is_empty() {
            return Vec::new();
        }
        let current_row = self
            .search
            .matches
            .get(self.search.current)
            .and_then(|found| self.find_match_row(found));
        let others: Vec<Range<f32>> = self.search.marks.as_ref().map_or_else(
            || {
                let other_rows: BTreeSet<usize> = self
                    .search
                    .matches
                    .iter()
                    .filter_map(|found| self.find_match_row(found))
                    .filter(|row| Some(*row) != current_row)
                    .collect();
                other_rows
                    .into_iter()
                    .map(|row| self.get_row_span(row))
                    .collect()
            },
            |(_, spans)| spans.clone(),
        );
        others
            .into_iter()
            .map(|span| (span, palette.search_match))
            .chain(current_row.map(|row| (self.get_row_span(row), palette.search_current)))
            .collect()
    }

    pub(super) fn cache_search_marks(&mut self) {
        let Some(tops) = self.row_tops.clone() else {
            return;
        };
        if self
            .search
            .marks
            .as_ref()
            .is_some_and(|(cached, _)| Rc::ptr_eq(cached, &tops))
        {
            return;
        }
        let buckets: BTreeSet<usize> = self
            .search
            .matches
            .chunk_by(|previous, next| previous.anchor == next.anchor)
            .filter_map(|line| self.find_match_row(&line[0]))
            .map(|row| (self.get_row_span(row).start * MARK_BUCKETS) as usize)
            .collect();
        let spans = buckets
            .into_iter()
            .map(|bucket| bucket as f32 / MARK_BUCKETS..(bucket + 1) as f32 / MARK_BUCKETS)
            .collect();
        self.search.marks = Some((tops, spans));
    }

    fn find_match_row(&self, found: &SearchMatch) -> Option<usize> {
        self.find_row(Row::Line(found.anchor))
            .or_else(|| self.find_row(Row::File(found.anchor.file)))
    }

    pub(super) fn bind_search_actions(root: Div, cx: &mut Context<Self>) -> Div {
        root.on_action(cx.listener(|view, _: &SelectNextMatch, _, cx| view.select_next_match(cx)))
            .on_action(cx.listener(|view, _: &OpenSearch, window, cx| {
                view.open_search(view.find_selected_text(), window, cx)
            }))
            .on_action(
                cx.listener(|view, _: &SelectPreviousMatch, _, cx| view.select_previous_match(cx)),
            )
            .on_action(cx.listener(|view, _: &ToggleCaseSensitive, _, cx| {
                view.toggle_search_option(SearchOption::CaseSensitive, cx)
            }))
            .on_action(cx.listener(|view, _: &ToggleWholeWord, _, cx| {
                view.toggle_search_option(SearchOption::WholeWord, cx)
            }))
            .on_action(cx.listener(|view, _: &ToggleRegex, _, cx| {
                view.toggle_search_option(SearchOption::Regex, cx)
            }))
    }
}
