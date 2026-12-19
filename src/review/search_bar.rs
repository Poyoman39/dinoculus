use std::collections::{BTreeSet, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Context, Div, ElementId, Entity, Focusable, IntoElement, KeyBinding, ListAlignment,
    ListState, MouseButton, ParentElement, Pixels, SharedString, Stateful, Styled, Subscription,
    Task, Window, actions, div, prelude::*, px, rgb, rgba,
};
use gpui_component::input::{Escape, InputEvent, InputState};
use gpui_component::{Icon, IconName};

use crate::diff::LineRef;
use crate::review::{LIST_OVERDRAW, ReviewView, Row, get_line_anchor, render_input};
use crate::search::{SearchMatch, SearchOption, find_matches};
use crate::text_zoom::scaled_px;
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
const MARK_BUCKETS: f32 = 1000.;
const COUNTER_WIDTH: f32 = 80.;
const NAV_BUTTON_WIDTH: f32 = 28.;
const NAV_ICON_SIZE: f32 = NAV_BUTTON_WIDTH / 2.;
const REFRESH_DELAY: Duration = Duration::from_millis(150);
const OPTION_LABELS: [(SearchOption, &str); 3] = [
    (SearchOption::CaseSensitive, "Aa"),
    (SearchOption::WholeWord, "wd"),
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

type SearchMarks = (Rc<[Pixels]>, Vec<Range<f32>>);

pub(super) struct SearchBar {
    input: Entity<InputState>,
    pub(super) visible: bool,
    options: HashSet<SearchOption>,
    pub(super) matches: Vec<SearchMatch>,
    invalid: bool,
    pub(super) current: usize,
    marks: Option<SearchMarks>,
    pub(super) filtering: bool,
    pub(super) full_list: Option<(Vec<Row>, ListState)>,
    pending_refresh: Task<()>,
    _subscription: Subscription,
}

impl SearchBar {
    pub fn new(window: &mut Window, cx: &mut Context<ReviewView>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let subscription =
            cx.subscribe(&input, |view: &mut ReviewView, _, event, cx| match event {
                InputEvent::Change => view.schedule_refresh(cx),
                InputEvent::PressEnter {
                    secondary: false,
                    shift: false,
                } => view.select_next_match(cx),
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
            filtering: false,
            full_list: None,
            pending_refresh: Task::ready(()),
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
        window.focus(&self.search.input.read(cx).focus_handle(cx), cx);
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
        let query = self.search.input.read(cx).value();
        let top = self.list_state.logical_scroll_top().item_ix;
        let first_line = self.rows.iter().skip(top).find_map(get_line_anchor);
        let filtering = !query.is_empty();
        if filtering && !self.search.filtering {
            self.search.full_list = Some((
                std::mem::take(&mut self.rows),
                std::mem::replace(
                    &mut self.list_state,
                    ListState::new(0, ListAlignment::Top, px(LIST_OVERDRAW)),
                ),
            ));
        }
        self.search.filtering = filtering;
        let results = find_matches(&self.review.files, &query, &self.search.options);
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
        let current = self.get_current_anchor();
        self.search.visible = false;
        self.search.matches = Vec::new();
        self.search.marks = None;
        self.search.invalid = false;
        if std::mem::take(&mut self.search.filtering) {
            self.stop_filtering(current, cx);
        }
        cx.notify();
    }

    fn schedule_refresh(&mut self, cx: &mut Context<Self>) {
        self.search.pending_refresh = cx.spawn(async move |view, cx| {
            cx.background_executor().timer(REFRESH_DELAY).await;
            view.update(cx, |view, cx| view.refresh_search(cx)).ok();
        });
    }

    fn refresh_search(&mut self, cx: &mut Context<Self>) {
        let was_filtering = self.search.filtering;
        let current = self.get_current_anchor();
        self.update_search_matches(cx);
        match (was_filtering, self.search.filtering) {
            (true, false) => self.stop_filtering(current, cx),
            (false, false) => {}
            _ => self.sync_rows(),
        }
        self.reveal_current_match(cx);
    }

    fn stop_filtering(&mut self, current: Option<LineRef>, cx: &mut Context<Self>) {
        if let Some((rows, list_state)) = self.search.full_list.take() {
            self.list_state = list_state;
            self.replace_rows(rows);
        }
        let rows = self.build_rows();
        if rows != self.rows {
            self.update_rows(rows);
        }
        if let Some(anchor) = current {
            self.scroll_to_line(anchor, cx);
        }
    }

    pub(super) fn discard_full_list(&mut self) {
        if let Some((rows, list_state)) = self.search.full_list.as_mut() {
            rows.clear();
            list_state.reset(0);
        }
    }

    fn get_current_anchor(&self) -> Option<LineRef> {
        self.search
            .matches
            .get(self.search.current)
            .map(|occurrence| occurrence.anchor)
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
        if let Some(anchor) = self.get_current_anchor() {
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
        let toggles = div()
            .flex()
            .items_center()
            .gap_0p5()
            .children(OPTION_LABELS.iter().map(|&(option, label)| {
                render_bar_button(label, palette)
                    .h(scaled_px(20.))
                    .px(scaled_px(4.))
                    .font_family(theme::MONO_FONT)
                    .text_size(scaled_px(12.))
                    .when(option == SearchOption::WholeWord, Styled::underline)
                    .when(self.search.options.contains(&option), |button| {
                        button
                            .bg(rgba(palette.accent_subtle))
                            .text_color(rgb(palette.accent))
                    })
                    .on_click(
                        cx.listener(move |view, _, _, cx| view.toggle_search_option(option, cx)),
                    )
                    .child(label)
            }));
        div()
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|view, _: &Escape, _, cx| view.close_search(cx)))
            .flex_none()
            .flex()
            .gap_1()
            .px_2()
            .py_1p5()
            .border_b_1()
            .border_color(rgb(palette.border_muted))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(render_input(&self.search.input).suffix(toggles)),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .mx_1()
                    .child(div().w(px(1.)).h(scaled_px(16.)).bg(rgb(palette.border))),
            )
            .child(
                render_bar_button("search-previous", palette)
                    .w(px(NAV_BUTTON_WIDTH))
                    .on_click(cx.listener(|view, _, _, cx| view.select_previous_match(cx)))
                    .child(Icon::new(IconName::ChevronLeft).size(px(NAV_ICON_SIZE))),
            )
            .child(
                render_bar_button("search-next", palette)
                    .w(px(NAV_BUTTON_WIDTH))
                    .on_click(cx.listener(|view, _, _, cx| view.select_next_match(cx)))
                    .child(Icon::new(IconName::ChevronRight).size(px(NAV_ICON_SIZE))),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .w(scaled_px(COUNTER_WIDTH))
                    .px(scaled_px(4.))
                    .text_size(scaled_px(12.))
                    .children(
                        counter.map(|(text, color)| div().text_color(rgb(color)).child(text)),
                    ),
            )
            .child(
                render_bar_button("search-close", palette)
                    .w(px(NAV_BUTTON_WIDTH))
                    .on_click(cx.listener(|view, _, _, cx| view.close_search(cx)))
                    .child(Icon::new(IconName::Close).size(px(NAV_ICON_SIZE))),
            )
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
        let tops = self.row_tops.clone();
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

fn render_bar_button(id: impl Into<ElementId>, palette: &Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .text_color(rgb(palette.text_muted))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(palette.hover)))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
}
