use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::iter::once;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    Context, DispatchPhase, Div, Entity, FocusHandle, HitboxBehavior, IntoElement, ListAlignment,
    ListOffset, ListState, ModifiersChangedEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, Pixels, Point, Render, ScrollEvent, ScrollHandle, SharedString, Styled,
    Subscription, Task, TouchPhase, Window, canvas, div, list, prelude::*, px, rgb,
};
use gpui_component::Sizable;
use gpui_component::input::{
    Enter, Escape, Input, InputEvent, InputState, Textarea, TextareaState,
};

use crate::attention::AttentionScores;
use crate::diff::{DiffLine, FileDiff, Hunk, LineRef, find_gap, get_line_position};
use crate::drafts::{
    describe_line, find_drafts_path, find_viewed_path, locate_comment, read_drafts, read_viewed,
    split_drafts,
};
use crate::highlight::{FileSpans, FullSource, spawn_highlighting};
use crate::load::{Loaded, Refs, Review, load_review};
use crate::review::attention_sort::AttentionSort;
use crate::review::collapse_slide::CollapseSlide;
use crate::review::comments::{Comment, CommentEditor};
use crate::review::dim::Dimming;
use crate::review::file_finder::FileFinder;
use crate::review::named_diffs::{ParkedDiff, build_parked_diffs};
use crate::review::review_keys::CloseSettings;
use crate::review::search_bar::SearchBar;
use crate::review::selection::{Selection, TextSelection};
use crate::review::settings_modal::SettingsModal;
use crate::review::threads::{PlacedThread, ReplyInputs, create_reply_input};
use crate::review::title_strip::format_window_title;
use crate::review::tree_card::{FlatTree, build_file_tree};
use crate::scrollbar::{
    SCROLLBAR_GUTTER, ScrollDrag, ScrollSource, render_scrollbar_for, render_scrollbar_marks,
};
use crate::settings::{FontSize, get_settings, set_font_size};
use crate::text_zoom::{self, ZoomDirection};
use crate::theme::{self, Palette};
use crate::trace::{FrameTrace, Section, install_trace, render_trace_probe, time_section};
use crate::tree::TreeNode;
use crate::window_chrome;

mod attention_sort;
mod collapse_slide;
pub(crate) mod comments;
mod diff_lines;
mod dim;
pub(crate) mod file_finder;
pub(crate) mod guided;
mod inline_notes;
mod line_menu;
pub(crate) mod named_diffs;
mod panel;
mod path_label;
pub(crate) mod review_keys;
mod row_model;
mod rows;
pub(crate) mod search_bar;
mod selection;
mod settings_modal;
mod thread_markers;
mod threads;
pub(crate) mod title_strip;
mod tree_card;

const TREE_WIDTH: f32 = 252.;
const PANEL_WIDTH: f32 = 340.;
const TREE_MIN_WIDTH: f32 = 160.;
const PANEL_MIN_WIDTH: f32 = 260.;
const DIFF_MIN_WIDTH: f32 = 320.;
const REVEAL_CONTEXT_ROWS: usize = 4;
const LIST_OVERDRAW: f32 = 600.;
const EXPAND_STEP: u32 = 20;
const COMMENT_MAX_ROWS: usize = 12;
#[derive(Clone, Copy)]
enum ResizedCard {
    Tree,
    Panel,
}

struct CardResize {
    card: ResizedCard,
    start_x: Pixels,
    start_width: f32,
}

pub struct Commands {
    pub load: Option<String>,
    pub submit: Option<String>,
    pub stdout: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Row {
    File(usize),
    Preview(usize),
    Hunk(usize, usize),
    Line(LineRef),
    Expanded(usize, usize, u32),
    Tail(usize),
    Thread(usize),
    ResolvedThread(usize),
    UnplacedThreads(usize),
    Comment(LineRef),
    Editor,
    Step(usize),
}

fn get_line_anchor(row: &Row) -> Option<LineRef> {
    match row {
        Row::Line(anchor) => Some(*anchor),
        _ => None,
    }
}

pub fn get_hunk_key(row: Row) -> Option<(usize, usize)> {
    match row {
        Row::Hunk(file, hunk) => Some((file, hunk)),
        Row::Line(anchor) | Row::Comment(anchor) => Some((anchor.file, anchor.hunk)),
        _ => None,
    }
}

#[derive(Default)]
struct GapLines {
    top: Range<u32>,
    hidden: Range<u32>,
    bottom: Range<u32>,
}

impl GapLines {
    fn count_hidden(&self) -> u32 {
        self.hidden.end - self.hidden.start
    }
}

#[derive(Clone, Copy)]
enum Direction {
    Down,
    Up,
}

const PULSE_DURATION: Duration = Duration::from_millis(600);
const WHEEL_GESTURE_GAP: Duration = Duration::from_millis(500);

#[derive(Default)]
struct CommentWheel {
    chained: bool,
    seen_motion: bool,
    deciding: bool,
    last_event: Option<Instant>,
    release: Option<Task<()>>,
}

impl CommentWheel {
    fn track(&mut self, event: &ScrollEvent, cx: &mut Context<ReviewView>) {
        let now = Instant::now();
        if matches!(event.touch_phase, TouchPhase::Started)
            || self
                .last_event
                .is_none_or(|last| now - last > WHEEL_GESTURE_GAP)
        {
            self.seen_motion = false;
        }
        self.deciding = !self.seen_motion;
        self.seen_motion |= is_moving(event);
        self.last_event = Some(now);
        if self.chained {
            self.arm_release(cx);
        }
    }

    fn chain(&mut self, event: &ScrollEvent, cx: &mut Context<ReviewView>) {
        if self.deciding && is_moving(event) {
            self.chained = true;
            self.arm_release(cx);
            cx.notify();
        }
    }

    fn arm_release(&mut self, cx: &mut Context<ReviewView>) {
        self.release = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(WHEEL_GESTURE_GAP).await;
            view.update(cx, |view, cx| {
                view.comment_wheel.chained = false;
                cx.notify();
            })
            .ok();
        }));
    }
}

fn is_moving(event: &ScrollEvent) -> bool {
    event.delta.pixel_delta(px(1.)) != Point::default()
}

pub struct ReviewView {
    pub commands: Commands,
    pub review: Review,
    pub rows: Vec<Row>,
    file_ranks: Vec<usize>,
    list_state: ListState,
    pub comments: BTreeMap<LineRef, Comment>,
    pub editor: Option<CommentEditor>,
    selection: Option<Selection>,
    text_selection: Option<TextSelection>,
    command_held: bool,
    hovered_word: Option<(LineRef, Range<usize>)>,
    pub submit_modal: Option<Entity<TextareaState>>,
    settings_modal: Option<SettingsModal>,
    flash: Option<LineRef>,
    flash_count: usize,
    flash_task: Option<Task<()>>,
    comment_wheel: CommentWheel,
    scroll_zoom: text_zoom::ScrollZoom,
    cursor: Option<LineRef>,
    pending_reveal: Option<usize>,
    panel_scroll: ScrollHandle,
    pub sending: bool,
    loading: bool,
    pub attention_scores: AttentionScores,
    attention_sort: AttentionSort,
    pub attention_hovered: Option<usize>,
    pub selected_event: usize,
    pub selected_output: usize,
    pub error: Option<SharedString>,
    pub threads: Vec<PlacedThread>,
    pub replies: BTreeMap<String, String>,
    pub resolves: BTreeSet<String>,
    tree: Vec<TreeNode>,
    flat_tree: FlatTree,
    collapsed_folders: HashSet<String>,
    collapsed_files: HashSet<SharedString>,
    pub viewed_files: HashSet<SharedString>,
    tree_visible: bool,
    tree_scroll: ScrollHandle,
    pub scroll_drag: Option<ScrollDrag>,
    tree_width: f32,
    guided_open_sections: BTreeSet<usize>,
    guided_closed_sections: BTreeSet<usize>,
    guided_hovered_header: Option<(&'static str, usize)>,
    guided_scroll: ScrollHandle,
    guided_followed_file: Option<usize>,
    panel_width: f32,
    card_resize: Option<CardResize>,
    trace: Option<Rc<FrameTrace>>,
    pub highlights: Vec<Option<FileSpans>>,
    pub full_sources: Vec<Option<FullSource>>,
    expanded_gaps: HashMap<(usize, usize), (u32, u32)>,
    highlighting: Task<()>,
    highlight_tasks: HashMap<usize, Task<()>>,
    row_tops: Rc<[Pixels]>,
    _appearance: Subscription,
    search: SearchBar,
    file_finder: FileFinder,
    focus_handle: FocusHandle,
    _focus_lost: Subscription,
    pub drafts_path: Option<PathBuf>,
    pub viewed_path: Option<PathBuf>,
    dimming: Dimming,
    expanded_threads: HashSet<String>,
    diff_names: Vec<Option<String>>,
    active_diff: usize,
    parked_diffs: Vec<Option<ParkedDiff>>,
    overflow_menu_open: bool,
    collapse_slide: Option<CollapseSlide>,
}

impl ReviewView {
    pub fn new(
        commands: Commands,
        loaded: Loaded,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let Loaded {
            title,
            mode,
            viewer,
            diffs,
            selected,
            folder,
        } = loaded;
        let drafts_path = find_drafts_path(commands.load.as_deref());
        let drafts = drafts_path.as_deref().map(read_drafts).unwrap_or_default();
        let viewed_path = find_viewed_path(commands.load.as_deref());
        let viewed = viewed_path.as_deref().map(read_viewed).unwrap_or_default();
        let diff_names: Vec<Option<String>> = diffs.iter().map(|diff| diff.name.clone()).collect();
        let (diff_drafts, shared) = split_drafts(drafts, &diff_names);
        let mut reply_inputs: ReplyInputs = shared
            .reply_boxes
            .iter()
            .map(|(id, text)| {
                (
                    id.clone(),
                    (
                        create_reply_input(text, window, cx),
                        create_reply_input("", window, cx),
                    ),
                )
            })
            .collect();
        let (parked_diffs, editor) = build_parked_diffs(
            diffs,
            selected,
            diff_drafts,
            &mut reply_inputs,
            &viewed,
            window,
            cx,
        );
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            theme::apply_appearance(window.appearance(), cx);
            cx.notify();
        });
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        let focus_lost = cx.on_focus_lost(window, |view, window, cx| {
            window.focus(&view.focus_handle, cx)
        });
        let trace = FrameTrace::from_env();
        if let Some(trace) = &trace {
            install_trace(trace.clone(), cx);
        }
        window.set_window_title(&format_window_title(&title));
        let mut view = Self {
            commands,
            tree: Vec::new(),
            flat_tree: FlatTree::default(),
            highlights: Vec::new(),
            full_sources: Vec::new(),
            expanded_gaps: HashMap::new(),
            highlighting: Task::ready(()),
            highlight_tasks: HashMap::new(),
            row_tops: Rc::default(),
            attention_scores: AttentionScores::default(),
            attention_sort: AttentionSort::default(),
            attention_hovered: None,
            review: Review {
                title,
                mode,
                refs: Refs::default(),
                files: Arc::default(),
                previews: Vec::new(),
                sources: Arc::default(),
                origins: HashMap::new(),
                viewer,
                folder,
            },
            rows: Vec::new(),
            file_ranks: Vec::new(),
            list_state: ListState::new(0, ListAlignment::Top, px(LIST_OVERDRAW)),
            comments: BTreeMap::new(),
            editor: None,
            selection: None,
            text_selection: None,
            command_held: false,
            hovered_word: None,
            submit_modal: None,
            settings_modal: None,
            flash: None,
            flash_count: 0,
            flash_task: None,
            comment_wheel: CommentWheel::default(),
            scroll_zoom: text_zoom::ScrollZoom::default(),
            cursor: None,
            pending_reveal: None,
            panel_scroll: ScrollHandle::new(),
            sending: false,
            loading: false,
            selected_event: 0,
            selected_output: 0,
            error: None,
            threads: Vec::new(),
            replies: shared.replies,
            resolves: shared.resolves,
            collapsed_folders: HashSet::new(),
            collapsed_files: HashSet::new(),
            viewed_files: HashSet::new(),
            tree_visible: true,
            tree_scroll: ScrollHandle::new(),
            scroll_drag: None,
            tree_width: TREE_WIDTH,
            guided_open_sections: BTreeSet::new(),
            guided_closed_sections: BTreeSet::new(),
            guided_hovered_header: None,
            guided_scroll: ScrollHandle::new(),
            guided_followed_file: None,
            panel_width: PANEL_WIDTH,
            card_resize: None,
            trace,
            _appearance: appearance,
            search: SearchBar::new(window, cx),
            file_finder: FileFinder::new(window, cx),
            focus_handle,
            _focus_lost: focus_lost,
            dimming: Dimming::default(),
            expanded_threads: HashSet::new(),
            drafts_path,
            viewed_path,
            diff_names,
            active_diff: selected,
            parked_diffs,
            overflow_menu_open: false,
            collapse_slide: None,
        };
        view.activate_diff(selected);
        view.retain_thread_drafts();
        view.reset_file_state(cx);
        view.reset_rows();
        view.restore_drafts(editor, shared.message, window, cx);
        view
    }

    fn snap_diff_scroll(&self, scale_factor: f32) {
        let top = self.list_state.logical_scroll_top();
        let scrolled = -self.list_state.scroll_px_offset_for_scrollbar().y;
        let snap = (scrolled * scale_factor).round() / scale_factor - scrolled;
        if snap != px(0.) {
            let offset = top.offset_in_item + snap;
            self.list_state.scroll_to(ListOffset {
                item_ix: top.item_ix,
                offset_in_item: if offset < px(0.) {
                    offset + px(1. / scale_factor)
                } else {
                    offset
                },
            });
        }
    }

    fn get_diff_line(&self, anchor: LineRef) -> &DiffLine {
        &self.review.files[anchor.file].hunks[anchor.hunk].lines[anchor.line]
    }

    pub fn count_pending(&self) -> usize {
        self.list_diffs()
            .map(|parts| parts.comments.len())
            .sum::<usize>()
            + self.replies.len()
            + self.resolves.len()
    }

    pub fn can_submit(&self) -> bool {
        !self.sending && (self.count_pending() > 0 || !self.review.mode.events.is_empty())
    }

    fn toggle_file_collapsed(&mut self, file: usize, cx: &mut Context<Self>) {
        let collapsed = !self.collapsed_files.contains(&self.review.files[file].path);
        self.set_file_collapsed_animated(file, collapsed, cx);
        cx.notify();
    }

    fn toggle_file_viewed(&mut self, file: usize, cx: &mut Context<Self>) {
        let path = self.review.files[file].path.clone();
        let viewed = !self.viewed_files.remove(&path);
        if viewed {
            self.viewed_files.insert(path);
        }
        self.set_file_collapsed_animated(file, viewed, cx);
        self.save_viewed();
        cx.notify();
    }

    fn set_file_collapsed(&mut self, file: usize, collapsed: bool, cx: &mut Context<Self>) {
        let path = self.review.files[file].path.clone();
        let changed = if collapsed {
            self.collapsed_files.insert(path)
        } else {
            self.collapsed_files.remove(&path)
        };
        if !changed {
            return;
        }
        if collapsed
            && self
                .editor
                .as_ref()
                .is_some_and(|editor| editor.anchor.file == file)
        {
            self.save_editor(cx);
        }
        let top = self.list_state.logical_scroll_top().item_ix;
        let header_span = self.find_row(Row::File(file)).map(|header| {
            (
                header,
                self.find_next_header(header).unwrap_or(self.rows.len()),
            )
        });
        self.sync_rows();
        if let Some((header, body_end)) = header_span
            && (header + 1..body_end).contains(&top)
        {
            self.list_state.scroll_to(ListOffset {
                item_ix: header,
                offset_in_item: px(0.),
            });
        }
    }

    fn find_top_header(&self) -> Option<(usize, usize)> {
        let top = self.list_state.logical_scroll_top().item_ix;
        let file = self.get_owning_file(*self.rows.get(top)?);
        self.find_row(Row::File(file)).map(|header| (header, file))
    }

    fn get_top_file(&self) -> Option<usize> {
        self.find_top_header().map(|(_, file)| file)
    }

    fn get_gap_lines(&self, file: usize, gap: usize) -> Option<GapLines> {
        split_gap(
            &self.review.files[file].hunks,
            self.full_sources.get(file).and_then(Option::as_ref),
            self.expanded_gaps.get(&(file, gap)),
            gap,
        )
    }

    fn expand_gap(
        &mut self,
        file: usize,
        gap: usize,
        direction: Direction,
        cx: &mut Context<Self>,
    ) {
        let Some(lines) = self.get_gap_lines(file, gap) else {
            return;
        };
        let step = EXPAND_STEP.min(lines.count_hidden());
        let revealed = self.expanded_gaps.entry((file, gap)).or_default();
        match direction {
            Direction::Down => revealed.0 += step,
            Direction::Up => revealed.1 += step,
        }
        self.sync_rows();
        cx.notify();
    }

    fn start_resize(&mut self, card: ResizedCard, start_x: Pixels) {
        let start_width = match card {
            ResizedCard::Tree => self.tree_width,
            ResizedCard::Panel => self.panel_width,
        };
        self.card_resize = Some(CardResize {
            card,
            start_x,
            start_width,
        });
    }

    fn resize_card(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) {
        let Some(resize) = self.card_resize.as_ref() else {
            return;
        };
        if event.pressed_button != Some(MouseButton::Left) {
            self.card_resize = None;
            return;
        }
        let delta = f32::from(event.position.x - resize.start_x);
        let visible_tree_width = if self.tree_visible {
            self.tree_width
        } else {
            0.
        };
        let free_width = f32::from(window.viewport_size().width) - DIFF_MIN_WIDTH - 4. * theme::GAP;
        match resize.card {
            ResizedCard::Tree => {
                self.tree_width = (resize.start_width + delta)
                    .min(free_width - self.panel_width)
                    .max(TREE_MIN_WIDTH)
            }
            ResizedCard::Panel => {
                self.panel_width = (resize.start_width - delta)
                    .min(free_width - visible_tree_width)
                    .max(PANEL_MIN_WIDTH)
            }
        }
        cx.notify();
    }

    fn open_in_editor(&mut self, anchor: LineRef, cx: &mut Context<Self>) {
        let (_, line) = get_line_position(self.get_diff_line(anchor));
        let path: &str = &self.review.files[anchor.file].path;
        let line = line.unwrap_or(1);
        let editor = &get_settings().editor;
        let is_zed = std::path::Path::new(editor).file_name() == Some("zed".as_ref());
        let args = is_zed
            .then(crate::settings::get_repo_root)
            .flatten()
            .map_or_else(
                || vec![format!("{path}:{line}")],
                |root| {
                    vec![
                        root.display().to_string(),
                        format!("{}:{line}", root.join(path).display()),
                    ]
                },
            );
        self.error = None;
        match std::process::Command::new(editor).args(args).spawn() {
            Ok(mut child) => {
                std::thread::spawn(move || child.wait());
            }
            Err(error) => {
                self.error = Some(format!("cannot run {}: {error}", get_settings().editor).into())
            }
        }
        cx.notify();
    }

    fn expand_to_line(&mut self, anchor: LineRef, cx: &mut Context<Self>) -> Option<usize> {
        self.expand_file_section(anchor.file);
        self.set_file_collapsed(anchor.file, false, cx);
        self.find_row(Row::Line(anchor))
    }

    fn scroll_to_line(&mut self, anchor: LineRef, cx: &mut Context<Self>) {
        if let Some(row) = self.expand_to_line(anchor, cx) {
            self.pending_reveal = Some(row);
        }
    }

    fn pulse_line(&mut self, anchor: LineRef, cx: &mut Context<Self>) {
        let Some(row) = self.expand_to_line(anchor, cx) else {
            return;
        };
        self.list_state.scroll_to(ListOffset {
            item_ix: row.saturating_sub(REVEAL_CONTEXT_ROWS),
            offset_in_item: px(0.),
        });
        self.flash = Some(anchor);
        self.flash_count = self.flash_count.wrapping_add(1);
        self.flash_task = Some(cx.spawn(async move |view, cx| {
            cx.background_executor().timer(PULSE_DURATION).await;
            view.update(cx, |view, cx| {
                view.flash = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        let Some(command) = self.commands.load.clone() else {
            return;
        };
        self.loading = true;
        self.error = None;
        cx.spawn_in(window, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { load_review(&command, &|_| {}) })
                .await;
            view.update_in(cx, |view, window, cx| view.apply_load(result, window, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn sync_rows(&mut self) {
        let rows = self.build_rows();
        self.update_rows(rows);
    }

    fn update_rows(&mut self, rows: Vec<Row>) {
        let prefix = self
            .rows
            .iter()
            .zip(&rows)
            .take_while(|(old, new)| old == new)
            .count();
        let suffix = self.rows[prefix..]
            .iter()
            .rev()
            .zip(rows[prefix..].iter().rev())
            .take_while(|(old, new)| old == new)
            .count();
        let replaced = prefix..self.rows.len() - suffix;
        let inserted = rows.len() - prefix - suffix;
        self.list_state.splice(replaced, inserted);
        self.replace_rows(rows);
    }

    fn replace_rows(&mut self, rows: Vec<Row>) {
        self.rows = rows;
        self.file_ranks = row_model::build_file_ranks(&self.rows, self.review.files.len());
        self.row_tops = self.build_row_tops();
    }

    fn reveal_row(&self, row: usize) {
        if !self.search.filtering && self.is_row_in_reach(row) {
            self.list_state.scroll_to_reveal_item(row);
        } else if !self.is_row_visible(row) {
            self.list_state.scroll_to(ListOffset {
                item_ix: row.saturating_sub(REVEAL_CONTEXT_ROWS),
                offset_in_item: px(0.),
            });
        }
    }

    fn is_row_visible(&self, row: usize) -> bool {
        let viewport = self.list_state.viewport_bounds();
        self.list_state.bounds_for_item(row).is_some_and(|bounds| {
            bounds.top() >= viewport.top() && bounds.bottom() <= viewport.bottom()
        })
    }

    fn reset_rows(&mut self) {
        self.replace_rows(self.build_rows());
        self.list_state.reset(self.rows.len());
    }

    fn reset_file_state(&mut self, cx: &mut Context<Self>) {
        let files = &self.review.files;
        self.tree = build_file_tree(files);
        self.highlights = files.iter().map(|_| None).collect();
        self.full_sources = files.iter().map(|_| None).collect();
        self.expanded_gaps = HashMap::new();
        self.highlight_tasks = HashMap::new();
        self.highlighting = if self.review.folder {
            Task::ready(())
        } else {
            spawn_highlighting(files.clone(), self.review.sources.clone(), cx)
        };
        self.refresh_tree_rows();
    }

    fn find_next_header(&self, header: usize) -> Option<usize> {
        self.rows
            .iter()
            .skip(header + 1)
            .position(|row| matches!(row, Row::File(_)))
            .map(|offset| header + 1 + offset)
    }

    fn build_rows(&self) -> Vec<Row> {
        let thread_rows: BTreeMap<LineRef, Vec<usize>> = self
            .threads
            .iter()
            .enumerate()
            .filter_map(|(index, placed)| placed.anchor.map(|anchor| (anchor, index)))
            .fold(BTreeMap::new(), |mut rows, (anchor, index)| {
                rows.entry(anchor).or_insert_with(Vec::new).push(index);
                rows
            });
        let kept_hunks: Option<HashSet<(usize, usize)>> = self.search.filtering.then(|| {
            self.search
                .matches
                .iter()
                .map(|found| (found.anchor.file, found.anchor.hunk))
                .collect()
        });
        let build_file_rows =
            |file: usize| self.build_file_rows(file, &thread_rows, kept_hunks.as_ref());
        self.build_guided_diff_rows(build_file_rows)
            .unwrap_or_else(|| {
                self.list_file_order()
                    .into_iter()
                    .flat_map(build_file_rows)
                    .collect()
            })
    }

    fn build_file_rows(
        &self,
        file: usize,
        thread_rows: &BTreeMap<LineRef, Vec<usize>>,
        kept_hunks: Option<&HashSet<(usize, usize)>>,
    ) -> Vec<Row> {
        let diff = &self.review.files[file];
        let is_shown = |hunk: usize| kept_hunks.is_none_or(|kept| kept.contains(&(file, hunk)));
        if kept_hunks.is_some() && !(0..diff.hunks.len()).any(is_shown) {
            return Vec::new();
        }
        let mut rows = vec![Row::File(file)];
        if self.collapsed_files.contains(&diff.path) {
            return rows;
        }
        rows.extend(self.build_unplaced_rows(file));
        if self.review.previews.get(file).is_some_and(Option::is_some) {
            rows.push(Row::Preview(file));
        }
        rows.extend(
            (0..diff.hunks.len())
                .filter(|hunk| is_shown(*hunk))
                .flat_map(|hunk| {
                    self.build_hunk_rows(file, hunk, hunk > 0 && is_shown(hunk - 1), thread_rows)
                }),
        );
        let tail = diff.hunks.len();
        if tail > 0 && !self.review.folder && is_shown(tail - 1) {
            let GapLines { top, hidden, .. } = self.get_gap_lines(file, tail).unwrap_or_default();
            rows.extend(top.map(|line| Row::Expanded(file, tail, line)));
            if !hidden.is_empty() {
                rows.push(Row::Tail(file));
            }
        }
        rows
    }

    fn build_hunk_rows(
        &self,
        file: usize,
        hunk: usize,
        previous_shown: bool,
        thread_rows: &BTreeMap<LineRef, Vec<usize>>,
    ) -> Vec<Row> {
        let line_count = self.review.files[file].hunks[hunk].lines.len();
        let line_rows = (0..line_count)
            .flat_map(|line| self.build_line_rows(LineRef { file, hunk, line }, thread_rows));
        if self.review.folder {
            return line_rows.collect();
        }
        let GapLines {
            top,
            hidden,
            bottom,
        } = self.get_gap_lines(file, hunk).unwrap_or_default();
        let joined = previous_shown && hidden.is_empty() && !(top.is_empty() && bottom.is_empty());
        let mut rows: Vec<Row> = top.map(|line| Row::Expanded(file, hunk, line)).collect();
        if !joined {
            rows.push(Row::Hunk(file, hunk));
        }
        rows.extend(bottom.map(|line| Row::Expanded(file, hunk, line)));
        rows.extend(line_rows);
        rows
    }

    fn build_line_rows(
        &self,
        anchor: LineRef,
        thread_rows: &BTreeMap<LineRef, Vec<usize>>,
    ) -> impl Iterator<Item = Row> {
        let note = if self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.anchor == anchor)
        {
            Some(Row::Editor)
        } else {
            self.comments
                .contains_key(&anchor)
                .then_some(Row::Comment(anchor))
        };
        once(Row::Line(anchor))
            .chain(
                thread_rows
                    .get(&anchor)
                    .into_iter()
                    .flatten()
                    .map(|thread| self.get_thread_row(*thread)),
            )
            .chain(note)
    }

    fn apply_load(
        &mut self,
        result: Result<Loaded, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.loading = false;
        match result {
            Ok(loaded) => self.apply_review(loaded, window, cx),
            Err(error) => self.error = Some(error.into()),
        }
        cx.notify();
    }

    fn apply_review(&mut self, loaded: Loaded, window: &mut Window, cx: &mut Context<Self>) {
        self.save_editor(cx);
        let Loaded {
            title,
            mode,
            viewer,
            diffs,
            selected: _,
            folder,
        } = loaded;
        let active_name = self.get_active_name();
        let next_active = diffs
            .iter()
            .position(|diff| diff.name.as_deref() == active_name)
            .unwrap_or(0);
        let same_diff = diffs.get(next_active).is_some_and(|diff| {
            diff.name.as_deref() == active_name
                && diff.files == self.review.files
                && diff.previews == self.review.previews
        });
        let old_files = self.review.files.clone();
        let dropped = self.replace_diffs(diffs, next_active, window, cx);
        if dropped > 0 {
            self.error = Some(
                format!("{dropped} draft comment(s) dropped: their lines left the diff").into(),
            );
        }
        if !same_diff {
            self.flash = None;
            self.cursor = self
                .cursor
                .and_then(|cursor| describe_line(&old_files, cursor, cursor, String::new()))
                .and_then(|line| locate_comment(&self.review.files, line))
                .map(|(anchor, _)| anchor);
            self.selection = None;
            self.text_selection = None;
            self.hovered_word = None;
        }
        if self.selected_event >= mode.events.len() {
            self.selected_event = 0;
        }
        self.attention_hovered = None;
        window.set_window_title(&format_window_title(&title));
        self.review.title = title;
        self.review.mode = mode;
        self.review.viewer = viewer;
        self.review.folder = folder;
        if same_diff {
            self.refresh_tree_rows();
            self.sync_rows();
        } else {
            self.reset_file_state(cx);
            self.discard_full_list();
            self.update_search_matches(cx);
            self.reset_rows();
        }
        self.save_viewed();
        self.save_drafts(cx);
    }
}

pub(super) fn render_corner_mask(palette: &Palette) -> Div {
    let r = px(theme::CARD_RADIUS);
    div()
        .absolute()
        .top(-r)
        .left(-r)
        .right(-r)
        .bottom(-r)
        .rounded(r * 2.)
        .border(r)
        .border_color(rgb(palette.window))
}

fn render_zoom_scroll_capture(cx: &mut Context<ReviewView>) -> impl IntoElement {
    let view = cx.entity();
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture
                    && hitbox.should_handle_scroll(window)
                    && let Some(delta_y) =
                        text_zoom::scroll_delta(event, event.modifiers.secondary(cx))
                {
                    cx.stop_propagation();
                    view.update(cx, |view, cx| {
                        if let Some(direction) = view.scroll_zoom.direction(delta_y) {
                            view.zoom_text(direction, cx);
                        }
                    });
                }
            })
        },
    )
    .absolute()
    .inset_0()
}

fn render_resize_handle(card: ResizedCard, cx: &mut Context<ReviewView>) -> Div {
    div()
        .flex_none()
        .w(px(theme::GAP))
        .h_full()
        .cursor_col_resize()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |view, event: &MouseDownEvent, _, _| {
                view.start_resize(card, event.position.x)
            }),
        )
}

fn render_input(input: &Entity<InputState>) -> Input {
    Input::new(input)
        .h_auto()
        .px_2()
        .py_1p5()
        .text_size(text_zoom::scaled_px(13.))
        .line_height(text_zoom::scaled_px(20.))
}

impl ReviewView {
    fn zoom_text(&mut self, direction: ZoomDirection, cx: &mut Context<Self>) {
        let next = text_zoom::zoom(text_zoom::current(), direction);
        self.apply_font_size(next, cx);
    }

    fn apply_font_size(&mut self, font_size: FontSize, cx: &mut Context<Self>) {
        if text_zoom::current() == font_size {
            return;
        }
        set_font_size(font_size);
        self.refresh_tree_rows();
        self.row_tops = self.build_row_tops();
        theme::apply_component_font_size(cx);
        cx.notify();
    }
}

pub fn slice_lines(files: &[FileDiff], start: LineRef, anchor: LineRef) -> &[DiffLine] {
    &files[anchor.file].hunks[anchor.hunk].lines[start.line..=anchor.line]
}

impl ReviewView {
    pub fn render_comment_input(
        &self,
        input: &Entity<TextareaState>,
        save: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cancel: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Div {
        let view = cx.entity();
        div()
            .key_context("CommentInput")
            .relative()
            .when(!self.comment_wheel.chained, |wrapper| wrapper.occlude())
            .on_scroll(
                cx.listener(|view, event: &ScrollEvent, _, cx| view.comment_wheel.chain(event, cx)),
            )
            .capture_action(cx.listener(move |view, action: &Enter, window, cx| {
                if action.secondary {
                    cx.stop_propagation();
                    save(view, window, cx);
                }
            }))
            .on_action(cx.listener(move |view, _: &Escape, window, cx| cancel(view, window, cx)))
            .child(
                Textarea::new(input)
                    .small()
                    .h_auto()
                    .py_1()
                    .text_size(text_zoom::scaled_px(13.))
                    .line_height(text_zoom::scaled_px(20.)),
            )
            .child(
                canvas(
                    |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                    move |_, hitbox, window, _| {
                        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture
                                && hitbox.should_handle_scroll(window)
                            {
                                view.update(cx, |view, cx| view.comment_wheel.track(event, cx));
                            }
                        })
                    },
                )
                .absolute()
                .inset_0(),
            )
    }
}

pub fn create_comment_input(
    placeholder: &'static str,
    content: &str,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> Entity<TextareaState> {
    let input = cx.new(|cx| {
        let mut input = TextareaState::new(window, cx)
            .auto_grow(1, COMMENT_MAX_ROWS)
            .placeholder(placeholder);
        input.insert(content.to_string(), window, cx);
        input
    });
    cx.subscribe(&input, |view: &mut ReviewView, _, event, cx| {
        if matches!(event, InputEvent::Change) {
            view.save_drafts(cx);
        }
    })
    .detach();
    input
}

fn split_gap(
    hunks: &[Hunk],
    source: Option<&FullSource>,
    revealed: Option<&(u32, u32)>,
    gap: usize,
) -> Option<GapLines> {
    let line_count = u32::try_from(source?.lines.len()).ok()?;
    let range = find_gap(hunks, gap, line_count);
    let (top, bottom) = revealed.copied().unwrap_or_default();
    let top_end = range.start.saturating_add(top).min(range.end);
    let bottom_start = range.end.saturating_sub(bottom).max(top_end);
    Some(GapLines {
        top: range.start..top_end,
        hidden: top_end..bottom_start,
        bottom: bottom_start..range.end,
    })
}

impl Render for ReviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        cx.on_next_frame(window, |view, _, cx| view.open_reached_next_step(cx));
        self.follow_guided_top_file();
        if let Some(trace) = &self.trace {
            trace.start_frame();
        }
        self.snap_diff_scroll(window.scale_factor());
        self.advance_collapse_slide(window);
        if let Some(row) = self.pending_reveal.take() {
            cx.on_next_frame(window, move |view, _, cx| {
                view.reveal_row(row);
                cx.notify();
            });
        }
        self.highlight_visible_files(window, cx);
        let palette = theme::get_palette(cx);
        let radii = window_chrome::update_window(window, cx);
        let diff = if self.rows.is_empty() {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(palette.text_muted))
                .child(if self.search.filtering {
                    "No results".to_string()
                } else if self.review.folder {
                    "No files".to_string()
                } else {
                    format!("No changes against {}", self.review.refs.base)
                })
                .into_any_element()
        } else {
            list(
                self.list_state.clone(),
                cx.processor(|view, row: usize, window, cx| view.render_row(row, window, cx)),
            )
            .size_full()
            .into_any_element()
        };
        let diff_source = ScrollSource::Model(self.list_state.clone(), self.row_tops.clone());
        let diff_scrollbar =
            render_scrollbar_for(diff_source, "diff-card", SCROLLBAR_GUTTER, palette, cx);
        let viewport = self.list_state.viewport_bounds().size.height;
        let attention_marks = render_scrollbar_marks(self.build_attention_marks(palette), viewport);
        self.cache_search_marks();
        let search_marks = render_scrollbar_marks(self.build_search_marks(palette), viewport);
        let cursor_marks = render_scrollbar_marks(self.build_cursor_marks(palette), viewport);
        let comment_marks = render_scrollbar_marks(self.build_comment_marks(palette), viewport);
        let modals_closed = self.submit_modal.is_none() && self.settings_modal.is_none();
        window_chrome::apply_radii(div(), radii)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.window))
            .text_color(rgb(palette.text))
            .text_size(text_zoom::scaled_px(13.))
            .on_mouse_move(cx.listener(|view, event, window, cx| {
                view.drag_scrollbar(event, cx);
                view.resize_card(event, window, cx)
            }))
            .on_modifiers_changed(cx.listener(|view, event: &ModifiersChangedEvent, _, cx| {
                view.scroll_zoom.reset();
                view.track_command(event.modifiers.platform, cx)
            }))
            .key_context(review_keys::KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .map(|root| Self::bind_zoom_actions(root, cx))
            .when(modals_closed, |root| {
                Self::bind_review_actions(
                    Self::bind_search_actions(Self::bind_file_finder_actions(root, cx), cx),
                    cx,
                )
            })
            .when(self.settings_modal.is_some(), |root| {
                root.on_action(
                    cx.listener(|view, _: &CloseSettings, _, cx| view.close_settings_modal(cx)),
                )
            })
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|view, _, _, cx| {
                    view.release_scrollbar(cx);
                    view.cancel_selection(cx);
                    view.release_text_selection();
                    view.card_resize = None
                }),
            )
            .child(time_section(
                self.trace.as_ref(),
                Section::Strip,
                self.render_title_strip(palette, window, cx),
            ))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .px(px(theme::GAP))
                    .pb(px(theme::GAP))
                    .when(self.tree_visible, |cards| {
                        cards.child(time_section(
                            self.trace.as_ref(),
                            Section::Tree,
                            if self.is_guided() {
                                self.render_guided_panel(palette, cx).into_any_element()
                            } else {
                                self.render_tree(palette, window, cx).into_any_element()
                            },
                        ))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .relative()
                            .rounded(px(theme::CARD_RADIUS))
                            .bg(rgb(palette.card))
                            .overflow_hidden()
                            .when(self.search.visible, |card| {
                                card.child(time_section(
                                    self.trace.as_ref(),
                                    Section::SearchBar,
                                    self.render_search_bar(palette, cx),
                                ))
                            })
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .child(time_section(self.trace.as_ref(), Section::Diff, diff))
                                    .children(self.render_sticky_header(palette, cx))
                                    .child(time_section(
                                        self.trace.as_ref(),
                                        Section::Scrollbar,
                                        attention_marks,
                                    ))
                                    .child(time_section(
                                        self.trace.as_ref(),
                                        Section::SearchMarks,
                                        search_marks,
                                    ))
                                    .child(time_section(
                                        self.trace.as_ref(),
                                        Section::Scrollbar,
                                        cursor_marks,
                                    ))
                                    .child(time_section(
                                        self.trace.as_ref(),
                                        Section::Scrollbar,
                                        comment_marks,
                                    ))
                                    .children(diff_scrollbar.map(|scrollbar| {
                                        time_section(
                                            self.trace.as_ref(),
                                            Section::Scrollbar,
                                            scrollbar,
                                        )
                                    })),
                            )
                            .child(render_corner_mask(palette)),
                    )
                    .child(render_resize_handle(ResizedCard::Panel, cx))
                    .child(time_section(
                        self.trace.as_ref(),
                        Section::Panel,
                        self.render_panel(palette, cx),
                    )),
            )
            .children(self.trace.clone().map(render_trace_probe))
            .children(self.render_overflow_menu(palette, window, cx))
            .children(self.render_submit_modal(palette, radii, cx))
            .children(self.render_file_finder(window, palette, cx))
            .children(self.render_settings_modal(palette, radii, cx))
            .child(render_zoom_scroll_capture(cx))
    }
}
