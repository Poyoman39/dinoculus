use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Write, stdout};
use std::iter::once;
use std::ops::{Range, RangeInclusive};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, AnyElement, App, ClipboardItem, Context, Div, Entity, FocusHandle,
    Focusable, FontWeight, Image, ImageFormat, IntoElement, ListAlignment, ListOffset, ListState,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement, Pixels, Render, ScrollHandle,
    SharedString, Styled, Subscription, Task, Window, div, img, list, prelude::*, px, rgb, rgba,
};
use gpui_component::input::{Enter, Escape, Input, InputEvent, InputState};

use crate::attention::{
    Attention, AttentionLevel, HunkScore, build_attention_scores, run_attention,
};
use crate::badge::{Badge, Tag, build_badge_markdown, parse_badge};
use crate::command::{TIMEOUT, run_shell};
use crate::diff::{DiffLine, FileDiff, Hunk, LineKind, find_gap};
use crate::dim::Dimming;
use crate::drafts::{
    DraftLine, DraftPosition, Drafts, find_drafts_path, find_viewed_path, read_drafts, read_viewed,
    write_drafts, write_viewed,
};
use crate::highlight::{FileSpans, Highlighter, LineSpans};
use crate::load::{Loaded, Preview, Review, Side, Thread, load_review};
use crate::panel::PANEL_WIDTH;
use crate::review_keys::{
    self, CloseSettings, CommentLine, Copy, CycleDim, OpenSettings, OpenSubmit, SelectNextFile,
    SelectNextHunk, SelectNextLine, SelectPreviousFile, SelectPreviousHunk, SelectPreviousLine,
    StartAttention, Step, ToggleViewed, line_anchor,
};
use crate::rows::PULSE_DURATION;
use crate::scrollbar::{ScrollDrag, ScrollSource, render_scrollbar, render_scrollbar_marks};
use crate::search::{SearchMatch, SearchOption};
use crate::search_bar::{
    OpenSearch, SearchBar, SelectNextMatch, SelectPreviousMatch, ToggleCaseSensitive, ToggleRegex,
    ToggleWholeWord,
};
use crate::settings::get_settings;
use crate::settings_modal::SettingsModal;
use crate::sidebar::{TREE_WIDTH, render_sidebar_toggle};
use crate::submit::{DraftComment, DraftReply, build_submission};
use crate::theme::{self, Palette};
use crate::trace::{FrameTrace, Section, install_trace, render_trace_probe, time_section};
use crate::tree::{TreeNode, build_tree};

const TREE_MIN_WIDTH: f32 = 160.;
const PANEL_MIN_WIDTH: f32 = 260.;
const DIFF_MIN_WIDTH: f32 = 320.;
const REVEAL_CONTEXT_ROWS: usize = 4;
pub const EXPAND_STEP: u32 = 20;
const COMMENT_MAX_ROWS: usize = 12;
const SPINNER_FRAMES: [&str; 4] = ["◐", "◓", "◑", "◒"];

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

static APP_ICON: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../assets/icon-32.png").to_vec(),
    ))
});

pub struct Commands {
    pub load: Option<String>,
    pub submit: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LineRef {
    pub file: usize,
    pub hunk: usize,
    pub line: usize,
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
    Comment(LineRef),
    Editor,
}

#[derive(Clone, PartialEq)]
pub struct Comment {
    pub start: LineRef,
    pub body: String,
}

#[derive(Clone, Copy)]
struct Selection {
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
struct TextSelection {
    origin: (LineRef, usize),
    head: (LineRef, usize),
    dragging: bool,
}

impl TextSelection {
    fn order(self) -> ((LineRef, usize), (LineRef, usize)) {
        (self.origin.min(self.head), self.origin.max(self.head))
    }
}

pub struct FullSource {
    pub lines: Vec<SharedString>,
    pub spans: Option<Vec<LineSpans>>,
}

#[derive(Default)]
pub struct GapLines {
    pub top: Range<u32>,
    pub hidden: Range<u32>,
    pub bottom: Range<u32>,
}

impl GapLines {
    pub fn count_hidden(&self) -> u32 {
        self.hidden.end - self.hidden.start
    }
}

#[derive(Clone, Copy)]
pub enum Direction {
    Down,
    Up,
}

pub struct Editor {
    pub start: LineRef,
    pub anchor: LineRef,
    pub input: Entity<InputState>,
    pub badge: Option<Badge>,
    _subscription: Subscription,
}

pub enum Status {
    Failed(SharedString),
}

pub struct PlacedThread {
    pub thread: Thread,
    pub file: Option<usize>,
    pub anchor: Option<LineRef>,
    pub reply: Entity<InputState>,
    pub inline_reply: Entity<InputState>,
}

pub struct SubmitModal {
    pub input: Entity<InputState>,
    _subscription: Subscription,
}

pub struct ReviewView {
    pub commands: Commands,
    pub review: Review,
    window_title: String,
    pub rows: Vec<Row>,
    pub list_state: ListState,
    pub comments: BTreeMap<LineRef, Comment>,
    pub editor: Option<Editor>,
    selection: Option<Selection>,
    text_selection: Option<TextSelection>,
    pub submit_modal: Option<SubmitModal>,
    pub settings_modal: Option<SettingsModal>,
    pub flash: Option<LineRef>,
    pub flash_count: usize,
    flash_task: Option<Task<()>>,
    pub cursor: Option<LineRef>,
    pending_reveal: Option<usize>,
    pub panel_scroll: ScrollHandle,
    pub sending: bool,
    pub loading: bool,
    pub attention_scores: HashMap<(usize, usize), HunkScore>,
    pub attention_hovered: Option<(usize, (usize, usize))>,
    attention_started: Option<Instant>,
    pub selected_event: usize,
    pub status: Option<Status>,
    pub threads: Vec<PlacedThread>,
    pub replies: BTreeMap<String, String>,
    pub resolves: BTreeSet<String>,
    pub tree: Vec<TreeNode>,
    pub collapsed_folders: HashSet<String>,
    pub collapsed_files: HashSet<SharedString>,
    pub viewed_files: HashSet<SharedString>,
    pub tree_visible: bool,
    pub tree_scroll: ScrollHandle,
    scroll_drag: Option<ScrollDrag>,
    pub tree_width: f32,
    pub panel_width: f32,
    card_resize: Option<CardResize>,
    viewport_width: Pixels,
    pub trace: Option<Rc<FrameTrace>>,
    pub highlights: Vec<Option<FileSpans>>,
    pub full_sources: Vec<Option<FullSource>>,
    expanded_gaps: HashMap<(usize, usize), (u32, u32)>,
    _highlighting: Task<()>,
    _appearance: Subscription,
    _bounds: Subscription,
    pub search: SearchBar,
    focus_handle: FocusHandle,
    _focus_lost: Subscription,
    drafts_path: Option<PathBuf>,
    viewed_path: Option<PathBuf>,
    pub dimming: Dimming,
}

impl ReviewView {
    pub fn new(
        commands: Commands,
        loaded: Loaded,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let Loaded { review, threads } = loaded;
        let drafts_path = find_drafts_path(commands.load.as_deref());
        let drafts = drafts_path.as_deref().map(read_drafts).unwrap_or_default();
        let previous_replies = drafts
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
        let threads = place_threads(&review.files, threads, previous_replies, window, cx);
        let comments = BTreeMap::new();
        let viewed_path = find_viewed_path(commands.load.as_deref());
        let viewed_files: HashSet<SharedString> = viewed_path
            .as_deref()
            .map(read_viewed)
            .unwrap_or_default()
            .into_iter()
            .map(|(path, fingerprint)| (SharedString::from(path), fingerprint))
            .filter(|(path, fingerprint)| {
                find_file(&review.files, path)
                    .is_some_and(|file| fingerprint_file(file) == *fingerprint)
            })
            .map(|(path, _)| path)
            .collect();
        let rows = build_rows(
            &review,
            &threads,
            &comments,
            &viewed_files,
            None,
            &[],
            &HashMap::new(),
        );
        let list_state = ListState::new(rows.len(), ListAlignment::Top, px(600.)).measure_all();
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            theme::apply_appearance(window.appearance(), cx);
            cx.notify();
        });
        let bounds = cx.observe_window_bounds(window, |view, window, _| {
            let width = window.viewport_size().width;
            if width != view.viewport_width {
                view.viewport_width = width;
                view.remeasure_rows(view.list_state.logical_scroll_top());
            }
        });
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle);
        let focus_lost =
            cx.on_focus_lost(window, |view, window, _| window.focus(&view.focus_handle));
        let trace = FrameTrace::from_env();
        if let Some(trace) = &trace {
            install_trace(trace.clone(), cx);
        }
        let mut view = Self {
            commands,
            window_title: format_window_title(&review.title),
            tree: build_file_tree(&review.files),
            highlights: review.files.iter().map(|_| None).collect(),
            full_sources: review.files.iter().map(|_| None).collect(),
            expanded_gaps: HashMap::new(),
            _highlighting: spawn_highlighting(review.files.clone(), review.sources.clone(), cx),
            attention_scores: build_attention_scores(&review.files, &review.attention),
            attention_hovered: None,
            review,
            rows,
            list_state,
            comments,
            editor: None,
            selection: None,
            text_selection: None,
            submit_modal: None,
            settings_modal: None,
            flash: None,
            flash_count: 0,
            flash_task: None,
            cursor: None,
            pending_reveal: None,
            panel_scroll: ScrollHandle::new(),
            sending: false,
            loading: false,
            attention_started: None,
            selected_event: 0,
            status: None,
            threads,
            replies: BTreeMap::new(),
            resolves: BTreeSet::new(),
            collapsed_folders: HashSet::new(),
            collapsed_files: viewed_files.clone(),
            viewed_files,
            tree_visible: true,
            tree_scroll: ScrollHandle::new(),
            scroll_drag: None,
            tree_width: TREE_WIDTH,
            panel_width: PANEL_WIDTH,
            card_resize: None,
            viewport_width: window.viewport_size().width,
            trace,
            _appearance: appearance,
            _bounds: bounds,
            search: SearchBar::new(window, cx),
            focus_handle,
            _focus_lost: focus_lost,
            dimming: Dimming::default(),
            drafts_path,
            viewed_path,
        };
        view.restore_drafts(drafts, window, cx);
        if get_settings().attention_auto {
            view.start_attention(window, cx);
        }
        view
    }

    fn restore_drafts(&mut self, drafts: Drafts, window: &mut Window, cx: &mut Context<Self>) {
        let files = &self.review.files;
        self.comments = drafts
            .comments
            .into_iter()
            .filter_map(|draft| locate_comment(files, draft))
            .collect();
        self.replies = drafts
            .replies
            .into_iter()
            .filter(|(id, _)| self.threads.iter().any(|placed| placed.thread.id == *id))
            .collect();
        self.resolves = drafts
            .resolves
            .into_iter()
            .filter(|id| {
                self.threads
                    .iter()
                    .any(|placed| placed.thread.id == *id && !placed.thread.resolved)
            })
            .collect();
        let editor = drafts.editor.and_then(|draft| locate_comment(files, draft));
        self.sync_rows();
        if let Some((anchor, comment)) = editor {
            self.show_editor(comment.start, anchor, &comment.body, window, cx);
        }
        if let Some(message) = drafts.message {
            self.show_submit_modal(&message, window, cx);
        }
    }

    fn save_drafts(&self, cx: &App) {
        let Some(path) = self.drafts_path.as_deref() else {
            return;
        };
        let files = &self.review.files;
        let drafts = Drafts {
            comments: self
                .comments
                .iter()
                .filter_map(|(anchor, comment)| {
                    describe_line(files, comment.start, *anchor, comment.body.clone())
                })
                .collect(),
            replies: self.replies.clone(),
            resolves: self.resolves.clone(),
            reply_boxes: self
                .threads
                .iter()
                .map(|placed| {
                    let panel = placed.reply.read(cx).text();
                    let text = if panel.len() == 0 {
                        placed.inline_reply.read(cx).text()
                    } else {
                        panel
                    };
                    (placed.thread.id.clone(), text.to_string())
                })
                .filter(|(_, text)| !text.is_empty())
                .collect(),
            editor: self.editor.as_ref().and_then(|editor| {
                let badge = editor.badge.map(build_badge_markdown).unwrap_or_default();
                let text = editor.input.read(cx).text();
                describe_line(files, editor.start, editor.anchor, format!("{badge}{text}"))
            }),
            message: self
                .submit_modal
                .as_ref()
                .map(|modal| modal.input.read(cx).text().to_string()),
        };
        write_drafts(path, &drafts);
    }

    fn save_viewed(&self) {
        let Some(path) = self.viewed_path.as_deref() else {
            return;
        };
        let viewed = self
            .review
            .files
            .iter()
            .filter(|file| self.viewed_files.contains(&file.path))
            .map(|file| (file.path.to_string(), fingerprint_file(file)))
            .collect();
        write_viewed(path, &viewed);
    }

    fn snap_diff_scroll(&self, scale_factor: f32) {
        let top = self.list_state.logical_scroll_top();
        let scrolled = -self.list_state.scroll_px_offset_for_scrollbar().y;
        let shift = (scrolled * scale_factor).round() / scale_factor - scrolled;
        if shift != px(0.) {
            let offset = top.offset_in_item + shift;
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

    pub fn diff_line(&self, anchor: LineRef) -> &DiffLine {
        &self.review.files[anchor.file].hunks[anchor.hunk].lines[anchor.line]
    }

    pub fn slice_lines(&self, start: LineRef, anchor: LineRef) -> &[DiffLine] {
        &self.review.files[anchor.file].hunks[anchor.hunk].lines[start.line..=anchor.line]
    }

    pub fn pending_count(&self) -> usize {
        self.comments.len() + self.replies.len() + self.resolves.len()
    }

    pub fn reveal_file(&mut self, file: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.iter().position(|row| *row == Row::File(file)) {
            self.list_state.scroll_to(ListOffset {
                item_ix: row,
                offset_in_item: px(0.),
            });
            cx.notify();
        }
    }

    pub fn toggle_folder(&mut self, path: &str, cx: &mut Context<Self>) {
        if !self.collapsed_folders.remove(path) {
            self.collapsed_folders.insert(path.to_string());
        }
        cx.notify();
    }

    pub fn toggle_tree(&mut self, cx: &mut Context<Self>) {
        self.tree_visible = !self.tree_visible;
        self.remeasure_rows(self.list_state.logical_scroll_top());
        cx.notify();
    }

    pub fn toggle_file_collapsed(&mut self, file: usize, cx: &mut Context<Self>) {
        let collapsed = !self.collapsed_files.contains(&self.review.files[file].path);
        self.set_file_collapsed(file, collapsed, cx);
        cx.notify();
    }

    pub fn toggle_file_viewed(&mut self, file: usize, cx: &mut Context<Self>) {
        let path = self.review.files[file].path.clone();
        let viewed = !self.viewed_files.remove(&path);
        if viewed {
            self.viewed_files.insert(path);
        }
        self.set_file_collapsed(file, viewed, cx);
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
        let Some(header) = self.rows.iter().position(|row| *row == Row::File(file)) else {
            return;
        };
        let body_end = self.rows[header + 1..]
            .iter()
            .position(|row| matches!(row, Row::File(_)))
            .map_or(self.rows.len(), |end| header + 1 + end);
        let top = self.list_state.logical_scroll_top().item_ix;
        self.sync_rows();
        if (header + 1..body_end).contains(&top) {
            self.list_state.scroll_to(ListOffset {
                item_ix: header,
                offset_in_item: px(0.),
            });
        }
    }

    pub fn top_file(&self) -> Option<usize> {
        let top = self.list_state.logical_scroll_top().item_ix;
        self.rows
            .get(..=top)?
            .iter()
            .rev()
            .find_map(|row| match row {
                Row::File(file)
                | Row::Preview(file)
                | Row::Hunk(file, _)
                | Row::Expanded(file, ..)
                | Row::Tail(file) => Some(*file),
                Row::Line(anchor) | Row::Comment(anchor) => Some(anchor.file),
                Row::Thread(thread) => self.threads.get(*thread).and_then(|placed| placed.file),
                Row::Editor => None,
            })
    }

    pub fn gap_lines(&self, file: usize, gap: usize) -> Option<GapLines> {
        split_gap(
            &self.review.files[file].hunks,
            self.full_sources.get(file).and_then(Option::as_ref),
            self.expanded_gaps.get(&(file, gap)),
            gap,
        )
    }

    pub fn expand_gap(
        &mut self,
        file: usize,
        gap: usize,
        direction: Direction,
        cx: &mut Context<Self>,
    ) {
        let Some(lines) = self.gap_lines(file, gap) else {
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

    pub fn render_scrollbar_for(
        &self,
        source: ScrollSource,
        group: &'static str,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        render_scrollbar(
            &source,
            group,
            palette.scroll_thumb,
            cx.processor(|view, drag: ScrollDrag, _, cx| {
                view.scroll_drag = Some(drag);
                cx.notify();
            }),
        )
    }

    fn drag_scrollbar(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if event.pressed_button == Some(MouseButton::Left) {
            if let Some(drag) = self.scroll_drag.as_ref() {
                drag.drag_to(event.position.y);
                cx.notify();
            }
        } else {
            self.release_scrollbar(cx);
        }
    }

    fn build_attention_marks(&self, palette: &Palette) -> Vec<(Range<f32>, u32)> {
        let total = self.rows.len().max(1) as f32;
        let scored: Vec<(usize, (usize, usize), AttentionLevel)> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let key = match row {
                    Row::Hunk(file, hunk) => Some((*file, *hunk)),
                    Row::Line(anchor) | Row::Comment(anchor) => Some((anchor.file, anchor.hunk)),
                    _ => None,
                }?;
                self.attention_scores
                    .get(&key)
                    .map(|scored| (index, key, scored.level))
            })
            .collect();
        scored
            .chunk_by(|previous, next| previous.1 == next.1)
            .filter_map(|chunk| Some((chunk.first()?, chunk.last()?)))
            .map(|((start, _, level), (end, _, _))| {
                (
                    *start as f32 / total..(*end + 1) as f32 / total,
                    level.to_rgba(palette.text_muted),
                )
            })
            .collect()
    }

    fn build_search_marks(&self, palette: &Palette) -> Vec<(Range<f32>, u32)> {
        if self.search.matches.is_empty() {
            return Vec::new();
        }
        let total = self.rows.len().max(1) as f32;
        let line_rows: BTreeMap<LineRef, usize> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| match row {
                Row::Line(anchor) => Some((*anchor, index)),
                _ => None,
            })
            .collect();
        let file_rows: HashMap<usize, usize> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| match row {
                Row::File(file) => Some((*file, index)),
                _ => None,
            })
            .collect();
        let find_row = |found: &SearchMatch| {
            line_rows
                .get(&found.anchor)
                .or_else(|| file_rows.get(&found.anchor.file))
                .copied()
        };
        let current_row = self
            .search
            .matches
            .get(self.search.current)
            .and_then(find_row);
        let other_rows: BTreeSet<usize> = self
            .search
            .matches
            .iter()
            .filter_map(find_row)
            .filter(|row| Some(*row) != current_row)
            .collect();
        other_rows
            .into_iter()
            .map(|row| (row, palette.search_match))
            .chain(current_row.map(|row| (row, palette.search_current)))
            .map(|(row, color)| (row as f32 / total..(row + 1) as f32 / total, color))
            .collect()
    }

    fn release_scrollbar(&mut self, cx: &mut Context<Self>) {
        if let Some(drag) = self.scroll_drag.take() {
            drag.release();
            cx.notify();
        }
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
        let widths = (self.tree_width, self.panel_width);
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
        if (self.tree_width, self.panel_width) != widths {
            self.remeasure_rows(self.list_state.logical_scroll_top());
        }
        cx.notify();
    }

    fn render_resize_handle(&self, card: ResizedCard, cx: &mut Context<Self>) -> impl IntoElement {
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

    pub fn open_editor(&mut self, anchor: LineRef, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .editor
            .as_ref()
            .is_some_and(|editor| editor.anchor == anchor)
        {
            return;
        }
        let existing = self.comments.get(&anchor).cloned().unwrap_or(Comment {
            start: anchor,
            body: String::new(),
        });
        self.show_editor(existing.start, anchor, &existing.body, window, cx);
    }

    pub fn start_selection(&mut self, anchor: LineRef, from_plus: bool, cx: &mut Context<Self>) {
        self.selection = Some(Selection {
            origin: anchor,
            end: anchor,
            from_plus,
        });
        self.text_selection = None;
        cx.notify();
    }

    pub fn start_text_selection(&mut self, anchor: LineRef, index: usize, cx: &mut Context<Self>) {
        self.text_selection = Some(TextSelection {
            origin: (anchor, index),
            head: (anchor, index),
            dragging: true,
        });
        cx.notify();
    }

    pub fn select_word(&mut self, anchor: LineRef, index: usize, cx: &mut Context<Self>) {
        let is_word = |character: char| character.is_alphanumeric() || character == '_';
        let text = &self.diff_line(anchor).text;
        let start = text[..index]
            .char_indices()
            .rev()
            .take_while(|(_, character)| is_word(*character))
            .last()
            .map_or(index, |(position, _)| position);
        let end = text[index..]
            .find(|character: char| !is_word(character))
            .map_or(text.len(), |offset| index + offset);
        self.text_selection = Some(TextSelection {
            origin: (anchor, start),
            head: (anchor, end),
            dragging: false,
        });
        cx.notify();
    }

    pub fn drag_over_line(&mut self, anchor: LineRef, index: usize, cx: &mut Context<Self>) {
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

    pub fn release_text_selection(&mut self) {
        if let Some(selection) = self.text_selection.as_mut() {
            selection.dragging = false;
        }
    }

    pub fn find_selected_range(&self, anchor: LineRef) -> Option<Range<usize>> {
        let ((start, from), (end, to)) = self.text_selection?.order();
        (start..=end).contains(&anchor).then(|| {
            let first = if anchor == start { from } else { 0 };
            let last = if anchor == end {
                to
            } else {
                self.diff_line(anchor).text.len()
            };
            first..last
        })
    }

    pub fn find_selected_text(&self) -> Option<String> {
        let text = self
            .rows
            .iter()
            .filter_map(line_anchor)
            .filter_map(|anchor| {
                self.find_selected_range(anchor)
                    .map(|range| self.diff_line(anchor).text.get(range).unwrap_or_default())
            })
            .collect::<Vec<_>>()
            .join("\n");
        Some(text).filter(|text| !text.is_empty())
    }

    fn copy_selected_text(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.find_selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub fn extend_selection(&mut self, anchor: LineRef, cx: &mut Context<Self>) {
        if let Some(selection) = self.selection.as_mut().filter(|selection| {
            selection.end != anchor
                && selection.origin.file == anchor.file
                && selection.origin.hunk == anchor.hunk
        }) {
            selection.end = anchor;
            cx.notify();
        }
    }

    pub fn finish_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            self.show_editor(start, anchor, &existing, window, cx);
        }
        cx.notify();
    }

    pub fn cancel_selection(&mut self, cx: &mut Context<Self>) {
        if self.selection.take().is_some() {
            cx.notify();
        }
    }

    pub fn find_selected_lines(&self) -> Option<RangeInclusive<LineRef>> {
        self.selection.map(Selection::order).or_else(|| {
            self.editor
                .as_ref()
                .map(|editor| editor.start..=editor.anchor)
        })
    }

    pub fn open_in_editor(&mut self, anchor: LineRef, cx: &mut Context<Self>) {
        let line = self.diff_line(anchor);
        let location = format!(
            "{}:{}",
            self.review.files[anchor.file].path,
            line.new.or(line.old).unwrap_or(1)
        );
        match std::process::Command::new(&get_settings().editor)
            .arg(location)
            .spawn()
        {
            Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
            Err(error) => {
                self.status = Some(Status::Failed(
                    format!("cannot run {}: {error}", get_settings().editor).into(),
                ));
                cx.notify();
            }
        }
    }

    fn show_editor(
        &mut self,
        start: LineRef,
        anchor: LineRef,
        existing: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (badge, text) =
            parse_badge(existing).map_or((None, existing), |(badge, rest)| (Some(badge), rest));
        let input = create_comment_input("Leave a comment", text, window, cx);
        let subscription = cx.subscribe(&input, |view: &mut Self, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                view.save_drafts(cx);
            }
        });
        window.focus(&input.read(cx).focus_handle(cx));
        self.editor = Some(Editor {
            start,
            anchor,
            input,
            badge,
            _subscription: subscription,
        });
        self.sync_rows();
        self.pending_reveal = self.rows.iter().position(|row| *row == Row::Editor);
        self.save_drafts(cx);
        cx.notify();
    }

    pub fn delete_comment(&mut self, anchor: LineRef, cx: &mut Context<Self>) {
        self.comments.remove(&anchor);
        self.sync_rows();
        self.save_drafts(cx);
        cx.notify();
    }

    pub fn toggle_badge_label(&mut self, label: Tag, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.badge = match editor.badge {
                Some(badge) if badge.label.name == label.name => None,
                badge => Some(Badge {
                    label,
                    decoration: badge.and_then(|badge| badge.decoration),
                }),
            };
            self.save_drafts(cx);
            cx.notify();
        }
    }

    pub fn toggle_badge_decoration(&mut self, decoration: Tag, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_mut() {
            editor.badge = editor.badge.map(|badge| Badge {
                decoration: (badge.decoration.map(|tag| tag.name) != Some(decoration.name))
                    .then_some(decoration),
                ..badge
            });
            self.save_drafts(cx);
            cx.notify();
        }
    }

    fn locate_line(&mut self, anchor: LineRef, cx: &mut Context<Self>) -> Option<usize> {
        self.set_file_collapsed(anchor.file, false, cx);
        self.rows.iter().position(|row| *row == Row::Line(anchor))
    }

    pub fn scroll_to_line(&mut self, anchor: LineRef, cx: &mut Context<Self>) {
        if let Some(row) = self.locate_line(anchor, cx) {
            self.pending_reveal = Some(row);
        }
    }

    pub fn reveal_line(&mut self, anchor: LineRef, cx: &mut Context<Self>) {
        let Some(row) = self.locate_line(anchor, cx) else {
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

    pub fn choose_event(&mut self, event: usize, cx: &mut Context<Self>) {
        self.selected_event = event;
        cx.notify();
    }

    pub fn open_submit_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_submit_modal("", window, cx);
    }

    fn show_submit_modal(&mut self, message: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.sending || self.pending_count() == 0 {
            return;
        }
        let input = create_comment_input("Leave a comment (optional)", message, window, cx);
        let subscription = cx.subscribe(&input, |view: &mut Self, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                view.save_drafts(cx);
            }
        });
        window.focus(&input.read(cx).focus_handle(cx));
        self.submit_modal = Some(SubmitModal {
            input,
            _subscription: subscription,
        });
        self.save_drafts(cx);
        cx.notify();
    }

    pub fn close_submit_modal(&mut self, cx: &mut Context<Self>) {
        self.submit_modal = None;
        self.save_drafts(cx);
        cx.notify();
    }

    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let body = self
            .submit_modal
            .take()
            .map(|modal| modal.input.read(cx).value().trim().to_string())
            .filter(|body| !body.is_empty());
        if self.sending || self.pending_count() == 0 {
            self.save_drafts(cx);
            cx.notify();
            return;
        }
        let comments = self.comments.iter().map(|(anchor, comment)| DraftComment {
            path: &self.review.files[anchor.file].path,
            lines: self.slice_lines(comment.start, *anchor),
            body: &comment.body,
        });
        let replies = self
            .replies
            .iter()
            .map(|(thread, body)| DraftReply { thread, body });
        let event = self
            .review
            .mode
            .events
            .get(self.selected_event)
            .map(String::as_str);
        let payload = build_submission(
            event,
            body.as_deref(),
            comments,
            replies,
            self.resolves.iter().map(String::as_str),
        )
        .to_string();
        let sent = (
            self.comments.clone(),
            self.replies.clone(),
            self.resolves.clone(),
        );
        let Some(command) = self.commands.submit.clone() else {
            println!("{payload}");
            stdout().flush().ok();
            if let Some(path) = self.drafts_path.as_deref() {
                write_drafts(path, &Drafts::default());
            }
            cx.quit();
            return;
        };
        self.sending = true;
        self.save_drafts(cx);
        self.status = None;
        cx.spawn_in(window, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { run_shell(&command, Some(&payload), Some(TIMEOUT)) })
                .await;
            view.update(cx, |view, cx| view.finish_submit(result, sent, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn start_attention(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(command) = get_settings()
            .attention_command
            .clone()
            .filter(|_| self.attention_started.is_none())
        else {
            return;
        };
        self.attention_started = Some(Instant::now());
        let files = self.review.files.clone();
        cx.spawn_in(window, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { run_attention(&command, &files) })
                .await;
            view.update(cx, |view, cx| view.finish_attention(result, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn finish_attention(&mut self, result: Result<Vec<Attention>, String>, cx: &mut Context<Self>) {
        self.attention_started = None;
        match result {
            Ok(attention) => {
                self.attention_scores = build_attention_scores(&self.review.files, &attention);
                self.attention_hovered = None;
            }
            Err(error) => self.status = Some(Status::Failed(error.into())),
        }
        cx.notify();
    }

    pub fn hover_attention(
        &mut self,
        row: usize,
        hunk: (usize, usize),
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        let next = if hovered {
            Some((row, hunk))
        } else {
            self.attention_hovered.filter(|current| current.0 != row)
        };
        if next != self.attention_hovered {
            self.attention_hovered = next;
            cx.notify();
        }
    }

    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        let Some(command) = self.commands.load.clone() else {
            return;
        };
        self.loading = true;
        cx.spawn_in(window, async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { load_review(&command) })
                .await;
            view.update_in(cx, |view, window, cx| view.apply_load(result, window, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    pub fn edit_reply(
        &mut self,
        thread: usize,
        inline: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = self
            .threads
            .get(thread)
            .map(|placed| placed.thread.id.clone())
        else {
            return;
        };
        let body = self.replies.remove(&id).unwrap_or_default();
        let input = create_reply_input(&body, window, cx);
        window.focus(&input.read(cx).focus_handle(cx));
        if let Some(placed) = self.threads.get_mut(thread) {
            let slot = if inline {
                &mut placed.inline_reply
            } else {
                &mut placed.reply
            };
            *slot = input;
        }
        self.remeasure_rows(self.list_state.logical_scroll_top());
        self.save_drafts(cx);
        cx.notify();
    }

    pub fn delete_reply(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        self.replies.remove(thread_id);
        self.remeasure_rows(self.list_state.logical_scroll_top());
        self.save_drafts(cx);
        cx.notify();
    }

    pub fn toggle_resolve(&mut self, thread_id: &str, cx: &mut Context<Self>) {
        if !self.resolves.remove(thread_id) {
            self.resolves.insert(thread_id.to_string());
        }
        self.remeasure_rows(self.list_state.logical_scroll_top());
        self.save_drafts(cx);
        cx.notify();
    }

    pub fn save_reply(
        &mut self,
        thread_id: String,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let body = input.read(cx).value().trim().to_string();
        if body.is_empty() {
            return;
        }
        self.replies.insert(thread_id, body);
        input.update(cx, |input, cx| input.set_value("", window, cx));
        self.remeasure_rows(self.list_state.logical_scroll_top());
        self.save_drafts(cx);
        cx.notify();
    }

    pub fn cancel_reply(
        &mut self,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        input.update(cx, |input, cx| input.set_value("", window, cx));
        self.save_drafts(cx);
    }

    pub fn close_editor(&mut self, cx: &mut Context<Self>) {
        self.editor = None;
        self.sync_rows();
        self.save_drafts(cx);
        cx.notify();
    }

    pub fn save_editor(&mut self, cx: &mut Context<Self>) {
        if let Some(editor) = self.editor.as_ref() {
            let value = editor.input.read(cx).value();
            let text = value.trim();
            if text.is_empty() {
                self.comments.remove(&editor.anchor);
            } else {
                let badge = editor.badge.map(build_badge_markdown).unwrap_or_default();
                self.comments.insert(
                    editor.anchor,
                    Comment {
                        start: editor.start,
                        body: format!("{badge}{text}"),
                    },
                );
            }
        }
        self.close_editor(cx);
    }

    fn sync_rows(&mut self) {
        let rows = build_rows(
            &self.review,
            &self.threads,
            &self.comments,
            &self.collapsed_files,
            self.editor.as_ref().map(|editor| editor.anchor),
            &self.full_sources,
            &self.expanded_gaps,
        );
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
        let top = shift_scroll_top(
            self.list_state.logical_scroll_top(),
            prefix..self.rows.len() - suffix,
            rows.len() - prefix - suffix,
        );
        self.rows = rows;
        self.remeasure_rows(top);
    }

    fn remeasure_rows(&self, top: ListOffset) {
        self.list_state.reset(self.rows.len());
        self.list_state.scroll_to(top);
    }

    fn finish_submit(
        &mut self,
        result: Result<String, String>,
        (sent_comments, sent_replies, sent_resolves): (
            BTreeMap<LineRef, Comment>,
            BTreeMap<String, String>,
            BTreeSet<String>,
        ),
        cx: &mut Context<Self>,
    ) {
        self.sending = false;
        match result {
            Ok(_) => {
                self.comments
                    .retain(|anchor, comment| sent_comments.get(anchor) != Some(comment));
                self.replies
                    .retain(|thread, body| sent_replies.get(thread) != Some(body));
                self.resolves
                    .retain(|thread| !sent_resolves.contains(thread));
                self.save_drafts(cx);
                cx.quit();
            }
            Err(error) => self.status = Some(Status::Failed(error.into())),
        }
        cx.notify();
    }

    fn apply_load(
        &mut self,
        result: Result<Loaded, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.loading = false;
        match result {
            Ok(Loaded { review, threads }) => {
                self.apply_review(review, threads, window, cx);
                if get_settings().attention_auto {
                    self.start_attention(window, cx);
                }
            }
            Err(error) => self.status = Some(Status::Failed(error.into())),
        }
        cx.notify();
    }

    fn apply_review(
        &mut self,
        review: Review,
        threads: Vec<Thread>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.save_editor(cx);
        let previous_replies: HashMap<String, (Entity<InputState>, Entity<InputState>)> = self
            .threads
            .drain(..)
            .map(|placed| (placed.thread.id, (placed.reply, placed.inline_reply)))
            .collect();
        let same_diff =
            self.review.files == review.files && self.review.previews == review.previews;
        if !same_diff {
            let drafts = self.comments.len();
            self.comments = remap_comments(
                &self.review.files,
                &review.files,
                std::mem::take(&mut self.comments),
            );
            let dropped = drafts - self.comments.len();
            if dropped > 0 {
                self.status = Some(Status::Failed(
                    format!("{dropped} draft comment(s) dropped: their lines left the diff").into(),
                ));
            }
            self.flash = None;
            self.cursor = self
                .cursor
                .and_then(|cursor| describe_line(&self.review.files, cursor, cursor, String::new()))
                .and_then(|line| locate_comment(&review.files, line))
                .map(|(anchor, _)| anchor);
            self.selection = None;
            self.text_selection = None;
            drop_changed_viewed(
                &mut self.viewed_files,
                &mut self.collapsed_files,
                &self.review.files,
                &review.files,
            );
            self.tree = build_file_tree(&review.files);
            self.highlights = review.files.iter().map(|_| None).collect();
            self.full_sources = review.files.iter().map(|_| None).collect();
            self.expanded_gaps = HashMap::new();
            self._highlighting =
                spawn_highlighting(review.files.clone(), review.sources.clone(), cx);
        }
        self.threads = place_threads(&review.files, threads, previous_replies, window, cx);
        self.replies
            .retain(|id, _| self.threads.iter().any(|placed| placed.thread.id == *id));
        self.resolves.retain(|id| {
            self.threads
                .iter()
                .any(|placed| placed.thread.id == *id && !placed.thread.resolved)
        });
        if self.selected_event >= review.mode.events.len() {
            self.selected_event = 0;
        }
        self.attention_scores = build_attention_scores(&review.files, &review.attention);
        self.attention_hovered = None;
        self.review = review;
        if same_diff {
            self.sync_rows();
        } else {
            let top = self.list_state.logical_scroll_top();
            self.rows = build_rows(
                &self.review,
                &self.threads,
                &self.comments,
                &self.collapsed_files,
                None,
                &self.full_sources,
                &self.expanded_gaps,
            );
            self.remeasure_rows(top);
            self.update_search_matches(cx);
            self.save_viewed();
        }
        self.save_drafts(cx);
    }
}

fn format_window_title(title: &str) -> String {
    format!("dinoculus — {title}")
}

fn shift_scroll_top(top: ListOffset, replaced: Range<usize>, inserted: usize) -> ListOffset {
    match top.item_ix {
        ix if replaced.contains(&ix) => ListOffset {
            item_ix: replaced.start,
            offset_in_item: px(0.),
        },
        ix if ix >= replaced.end => ListOffset {
            item_ix: ix - replaced.len() + inserted,
            ..top
        },
        _ => top,
    }
}

fn build_file_tree(files: &[FileDiff]) -> Vec<TreeNode> {
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_ref()).collect();
    build_tree(&paths)
}

pub fn render_input(input: &Entity<InputState>) -> Input {
    Input::new(input)
        .h_auto()
        .px_2()
        .py_1p5()
        .text_size(px(13.))
        .line_height(px(20.))
}

pub fn render_comment_input(
    input: &Entity<InputState>,
    save: impl Fn(&mut ReviewView, &mut Window, &mut Context<ReviewView>) + 'static,
    cancel: impl Fn(&mut ReviewView, &mut Window, &mut Context<ReviewView>) + 'static,
    cx: &mut Context<ReviewView>,
) -> Div {
    div()
        .capture_action(cx.listener(move |view, action: &Enter, window, cx| {
            if action.secondary {
                cx.stop_propagation();
                save(view, window, cx);
            }
        }))
        .on_action(cx.listener(move |view, _: &Escape, window, cx| cancel(view, window, cx)))
        .child(render_input(input))
}

fn create_comment_input(
    placeholder: &'static str,
    content: &str,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> Entity<InputState> {
    cx.new(|cx| {
        let mut input = InputState::new(window, cx)
            .auto_grow(1, COMMENT_MAX_ROWS)
            .placeholder(placeholder);
        input.insert(content.to_string(), window, cx);
        input
    })
}

fn create_reply_input(
    content: &str,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> Entity<InputState> {
    let input = create_comment_input("Reply", content, window, cx);
    cx.subscribe(&input, |view: &mut ReviewView, _, event, cx| {
        if matches!(event, InputEvent::Change) {
            view.save_drafts(cx);
            cx.notify();
        }
    })
    .detach();
    input
}

fn place_threads(
    files: &[FileDiff],
    threads: Vec<Thread>,
    mut previous_replies: HashMap<String, (Entity<InputState>, Entity<InputState>)>,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> Vec<PlacedThread> {
    let mut placed: Vec<PlacedThread> = threads
        .into_iter()
        .map(|thread| {
            let file = files
                .iter()
                .position(|file| file.path.as_ref() == thread.path);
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
    placed.sort_by(|a, b| thread_order(a).cmp(&thread_order(b)));
    placed
}

fn spawn_highlighting(
    files: Arc<[FileDiff]>,
    sources: Arc<[Option<Preview>]>,
    cx: &mut Context<ReviewView>,
) -> Task<()> {
    cx.spawn(async move |view, cx| {
        let background = cx.background_executor().clone();
        let highlighter = Arc::new(background.spawn(async { Highlighter::load() }).await);
        for file in 0..files.len() {
            let highlighter = highlighter.clone();
            let diffs = files.clone();
            let sources = sources.clone();
            let (spans, full_source) = background
                .spawn(async move {
                    let diff = &diffs[file];
                    let source = sources[file].as_ref().filter(|_| !diff.hunks.is_empty());
                    let old = source.and_then(|source| read_source(source.old.as_deref()));
                    let new = source.and_then(|source| read_source(source.new.as_deref()));
                    let (spans, source_spans) = highlighter
                        .highlight_file(diff, old.as_deref(), new.as_deref())
                        .map_or((None, None), |highlighted| {
                            (Some(highlighted.hunks), highlighted.source)
                        });
                    let full_source = new.map(|content| FullSource {
                        lines: content
                            .lines()
                            .map(|line| SharedString::from(line.to_string()))
                            .collect(),
                        spans: source_spans,
                    });
                    (spans, full_source)
                })
                .await;
            let stored = view.update(cx, |view, cx| {
                if spans.is_some() {
                    view.highlights[file] = spans;
                    cx.notify();
                }
                if full_source.is_some() {
                    view.full_sources[file] = full_source;
                    view.sync_rows();
                    cx.notify();
                }
            });
            if stored.is_err() {
                return;
            }
        }
    })
}

fn read_source(path: Option<&Path>) -> Option<String> {
    std::fs::read_to_string(path?)
        .ok()
        .map(|content| content.replace('\t', "    "))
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

fn thread_order(placed: &PlacedThread) -> (usize, &str, Option<LineRef>) {
    (
        placed.file.unwrap_or(usize::MAX),
        &placed.thread.path,
        placed.anchor,
    )
}

fn build_rows(
    review: &Review,
    threads: &[PlacedThread],
    comments: &BTreeMap<LineRef, Comment>,
    collapsed: &HashSet<SharedString>,
    editing: Option<LineRef>,
    full_sources: &[Option<FullSource>],
    expanded: &HashMap<(usize, usize), (u32, u32)>,
) -> Vec<Row> {
    let thread_rows: BTreeMap<LineRef, Vec<usize>> = threads
        .iter()
        .enumerate()
        .filter_map(|(index, placed)| placed.anchor.map(|anchor| (anchor, index)))
        .fold(BTreeMap::new(), |mut rows, (anchor, index)| {
            rows.entry(anchor).or_insert_with(Vec::new).push(index);
            rows
        });
    let thread_rows = &thread_rows;
    review
        .files
        .iter()
        .enumerate()
        .flat_map(|(file, diff)| {
            let source = full_sources.get(file).and_then(Option::as_ref);
            let gap_lines = move |gap: usize| {
                split_gap(&diff.hunks, source, expanded.get(&(file, gap)), gap).unwrap_or_default()
            };
            let tail = diff.hunks.len();
            let body = (!collapsed.contains(&diff.path)).then(move || {
                review
                    .previews
                    .get(file)
                    .is_some_and(Option::is_some)
                    .then_some(Row::Preview(file))
                    .into_iter()
                    .chain(
                        diff.hunks
                            .iter()
                            .enumerate()
                            .flat_map(move |(hunk, lines)| {
                                let GapLines {
                                    top,
                                    hidden,
                                    bottom,
                                } = gap_lines(hunk);
                                let joined = hunk > 0
                                    && hidden.is_empty()
                                    && !(top.is_empty() && bottom.is_empty());
                                top.map(move |line| Row::Expanded(file, hunk, line))
                                    .chain((!joined).then_some(Row::Hunk(file, hunk)))
                                    .chain(bottom.map(move |line| Row::Expanded(file, hunk, line)))
                                    .chain((0..lines.lines.len()).flat_map(move |line| {
                                        let anchor = LineRef { file, hunk, line };
                                        let note = if editing == Some(anchor) {
                                            Some(Row::Editor)
                                        } else {
                                            comments
                                                .contains_key(&anchor)
                                                .then_some(Row::Comment(anchor))
                                        };
                                        once(Row::Line(anchor))
                                            .chain(
                                                thread_rows
                                                    .get(&anchor)
                                                    .into_iter()
                                                    .flatten()
                                                    .copied()
                                                    .map(Row::Thread),
                                            )
                                            .chain(note)
                                    }))
                            }),
                    )
                    .chain(
                        (tail > 0)
                            .then(move || {
                                let GapLines { top, hidden, .. } = gap_lines(tail);
                                top.map(move |line| Row::Expanded(file, tail, line))
                                    .chain((!hidden.is_empty()).then_some(Row::Tail(file)))
                            })
                            .into_iter()
                            .flatten(),
                    )
            });
            once(Row::File(file)).chain(body.into_iter().flatten())
        })
        .collect()
}

fn drop_changed_viewed(
    viewed: &mut HashSet<SharedString>,
    collapsed: &mut HashSet<SharedString>,
    old_files: &[FileDiff],
    new_files: &[FileDiff],
) {
    viewed.retain(|path| {
        let unchanged = find_file(old_files, path)
            .zip(find_file(new_files, path))
            .is_some_and(|(old, new)| old == new);
        if !unchanged {
            collapsed.remove(path);
        }
        unchanged
    });
}

fn find_file<'a>(files: &'a [FileDiff], path: &SharedString) -> Option<&'a FileDiff> {
    files.iter().find(|file| file.path == *path)
}

fn fingerprint_file(file: &FileDiff) -> u64 {
    let mut hasher = DefaultHasher::new();
    file.hash(&mut hasher);
    hasher.finish()
}

fn find_line(files: &[FileDiff], file: usize, side: Side, target: u32) -> Option<LineRef> {
    files[file]
        .hunks
        .iter()
        .enumerate()
        .find_map(|(hunk, diff)| {
            diff.lines
                .iter()
                .position(|line| match side {
                    Side::Right => line.kind != LineKind::Removed && line.new == Some(target),
                    Side::Left => line.kind != LineKind::Added && line.old == Some(target),
                })
                .map(|line| LineRef { file, hunk, line })
        })
}

fn remap_comments(
    old_files: &[FileDiff],
    new_files: &[FileDiff],
    comments: BTreeMap<LineRef, Comment>,
) -> BTreeMap<LineRef, Comment> {
    comments
        .into_iter()
        .filter_map(|(anchor, comment)| {
            describe_line(old_files, comment.start, anchor, comment.body)
                .and_then(|draft| locate_comment(new_files, draft))
        })
        .collect()
}

fn describe_position(line: &DiffLine) -> Option<DraftPosition> {
    match line.kind {
        LineKind::Removed => Some(DraftPosition {
            side: Side::Left,
            line: line.old?,
        }),
        LineKind::Added | LineKind::Context => Some(DraftPosition {
            side: Side::Right,
            line: line.new?,
        }),
    }
}

fn describe_line(
    files: &[FileDiff],
    start: LineRef,
    anchor: LineRef,
    body: String,
) -> Option<DraftLine> {
    let file = &files[anchor.file];
    let lines = &file.hunks[anchor.hunk].lines;
    let DraftPosition { side, line } = describe_position(&lines[anchor.line])?;
    let start = if start == anchor {
        None
    } else {
        Some(describe_position(&lines[start.line])?)
    };
    Some(DraftLine {
        path: file.path.to_string(),
        side,
        line,
        start,
        body,
    })
}

fn locate_comment(files: &[FileDiff], draft: DraftLine) -> Option<(LineRef, Comment)> {
    let file = files
        .iter()
        .position(|file| file.path.as_ref() == draft.path)?;
    let anchor = find_line(files, file, draft.side, draft.line)?;
    let start = draft
        .start
        .map_or(Some(anchor), |start| {
            find_line(files, file, start.side, start.line)
        })
        .filter(|start| start.hunk == anchor.hunk && start.line <= anchor.line)?;
    Some((
        anchor,
        Comment {
            start,
            body: draft.body,
        },
    ))
}

impl Render for ReviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(trace) = &self.trace {
            trace.start_frame();
        }
        self.snap_diff_scroll(window.scale_factor());
        if let Some(row) = self.pending_reveal.take() {
            cx.on_next_frame(window, move |view, _, cx| {
                view.list_state.scroll_to_reveal_item(row);
                cx.notify();
            });
        }
        let title = format_window_title(&self.review.title);
        if title != self.window_title {
            window.set_window_title(&title);
            self.window_title = title;
        }
        let palette = theme::active(cx);
        let diff = if self.rows.is_empty() {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(palette.text_muted))
                .child(format!("No changes against {}", self.review.refs.base))
                .into_any_element()
        } else {
            list(
                self.list_state.clone(),
                cx.processor(|view, row: usize, window, cx| view.render_row(row, window, cx)),
            )
            .size_full()
            .into_any_element()
        };
        let diff_scrollbar = self.render_scrollbar_for(
            ScrollSource::List(self.list_state.clone()),
            "diff-card",
            palette,
            cx,
        );
        let attention_marks = render_scrollbar_marks(self.build_attention_marks(palette));
        let search_marks = render_scrollbar_marks(self.build_search_marks(palette));
        let modals_closed = self.submit_modal.is_none() && self.settings_modal.is_none();
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.window))
            .text_color(rgb(palette.text))
            .text_size(px(13.))
            .on_mouse_move(cx.listener(|view, event, window, cx| {
                view.drag_scrollbar(event, cx);
                view.resize_card(event, window, cx)
            }))
            .key_context(review_keys::KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .when(modals_closed, |root| {
                root.on_action(
                    cx.listener(|view, _: &OpenSearch, window, cx| view.open_search(window, cx)),
                )
                .on_action(
                    cx.listener(|view, _: &SelectNextMatch, _, cx| view.select_next_match(cx)),
                )
                .on_action(cx.listener(|view, _: &SelectPreviousMatch, _, cx| {
                    view.select_previous_match(cx)
                }))
                .on_action(cx.listener(|view, _: &ToggleCaseSensitive, _, cx| {
                    view.toggle_search_option(SearchOption::CaseSensitive, cx)
                }))
                .on_action(cx.listener(|view, _: &ToggleWholeWord, _, cx| {
                    view.toggle_search_option(SearchOption::WholeWord, cx)
                }))
                .on_action(cx.listener(|view, _: &ToggleRegex, _, cx| {
                    view.toggle_search_option(SearchOption::Regex, cx)
                }))
                .on_action(
                    cx.listener(|view, _: &SelectNextLine, _, cx| view.select_next(Step::Line, cx)),
                )
                .on_action(cx.listener(|view, _: &SelectPreviousLine, _, cx| {
                    view.select_previous(Step::Line, cx)
                }))
                .on_action(
                    cx.listener(|view, _: &SelectNextHunk, _, cx| view.select_next(Step::Hunk, cx)),
                )
                .on_action(cx.listener(|view, _: &SelectPreviousHunk, _, cx| {
                    view.select_previous(Step::Hunk, cx)
                }))
                .on_action(
                    cx.listener(|view, _: &SelectNextFile, _, cx| view.select_next(Step::File, cx)),
                )
                .on_action(cx.listener(|view, _: &SelectPreviousFile, _, cx| {
                    view.select_previous(Step::File, cx)
                }))
                .on_action(cx.listener(|view, _: &CommentLine, window, cx| {
                    view.comment_cursor_line(window, cx)
                }))
                .on_action(
                    cx.listener(|view, _: &ToggleViewed, _, cx| view.toggle_cursor_file_viewed(cx)),
                )
                .on_action(cx.listener(|view, _: &OpenSubmit, window, cx| {
                    view.open_submit_modal(window, cx)
                }))
                .on_action(cx.listener(|view, _: &CycleDim, _, cx| view.cycle_dim(cx)))
                .on_action(cx.listener(|view, _: &StartAttention, window, cx| {
                    view.start_attention(window, cx)
                }))
                .on_action(cx.listener(|view, _: &Copy, _, cx| view.copy_selected_text(cx)))
                .on_action(cx.listener(|view, _: &OpenSettings, window, cx| {
                    view.open_settings_modal(window, cx)
                }))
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
                self.render_title_strip(palette, cx),
            ))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .px(px(theme::GAP))
                    .pb(px(theme::GAP))
                    .when(self.tree_visible, |cards| {
                        cards
                            .child(time_section(
                                self.trace.as_ref(),
                                Section::Tree,
                                self.render_tree(palette, cx),
                            ))
                            .child(self.render_resize_handle(ResizedCard::Tree, cx))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .rounded(px(theme::CARD_RADIUS))
                            .border_1()
                            .border_color(rgb(palette.border))
                            .bg(rgb(palette.card))
                            .overflow_hidden()
                            .when(self.search.visible, |card| {
                                card.child(self.render_search_bar(palette, cx))
                            })
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .child(time_section(self.trace.as_ref(), Section::Diff, diff))
                                    .children(self.render_sticky_header(palette, cx))
                                    .child(attention_marks)
                                    .child(search_marks)
                                    .children(diff_scrollbar),
                            ),
                    )
                    .child(self.render_resize_handle(ResizedCard::Panel, cx))
                    .child(time_section(
                        self.trace.as_ref(),
                        Section::Panel,
                        self.render_panel(palette, cx),
                    )),
            )
            .child(self.render_dim_switch(palette, cx))
            .children(self.trace.clone().map(render_trace_probe))
            .children(self.render_submit_modal(palette, cx))
            .children(self.render_settings_modal(palette, cx))
    }
}

impl ReviewView {
    fn render_title_strip(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let added: usize = self.review.files.iter().map(|file| file.added).sum();
        let removed: usize = self.review.files.iter().map(|file| file.removed).sum();
        let file_count = self.review.files.len();
        let files_label = if file_count == 1 { "file" } else { "files" };
        let colors = self.review.mode.colors(palette);
        div()
            .id("title-strip")
            .flex_none()
            .h(px(theme::TITLEBAR_HEIGHT))
            .flex()
            .items_center()
            .gap_2()
            .pl(px(theme::TRAFFIC_LIGHTS_WIDTH))
            .pr(px(theme::GAP + 6.))
            .text_size(px(12.))
            .text_color(rgb(palette.text_muted))
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
            .child(render_sidebar_toggle(self.tree_visible, palette, cx))
            .child(img(APP_ICON.clone()).size(px(14.)).flex_none())
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(palette.text))
                    .child("dinoculus"),
            )
            .child(
                div()
                    .flex_none()
                    .px_2()
                    .py_0p5()
                    .rounded_full()
                    .bg(rgba(colors.tint))
                    .text_color(rgb(colors.accent))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(11.))
                    .child(self.review.mode.label.clone()),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_shrink()
                    .truncate()
                    .text_color(rgb(palette.text))
                    .child(self.review.title.clone()),
            )
            .when_some(self.review.link.as_ref(), |strip, link| {
                let url = link.url.clone();
                strip.child(
                    render_pill(palette)
                        .id("link")
                        .text_color(rgb(palette.accent))
                        .cursor_pointer()
                        .hover(|style| style.underline())
                        .on_click(move |_, _, cx| cx.open_url(&url))
                        .child(link.label.clone()),
                )
            })
            .child(
                render_pill(palette)
                    .font_family(theme::MONO_FONT)
                    .child(self.review.refs.head.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(rgb(palette.text_faint))
                    .child("vs"),
            )
            .child(
                render_pill(palette)
                    .font_family(theme::MONO_FONT)
                    .child(self.review.refs.base.clone()),
            )
            .child(div().flex_1())
            .when(get_settings().attention_command.is_some(), |strip| {
                strip.child(self.render_attention_pill(palette, cx))
            })
            .child(format!("{file_count} {files_label} changed"))
            .child(
                div()
                    .text_color(rgb(palette.text_faint))
                    .child(format!("{} / {file_count} viewed", self.viewed_files.len())),
            )
            .child(
                div()
                    .text_color(rgb(palette.added_text))
                    .child(format!("+{added}")),
            )
            .child(
                div()
                    .text_color(rgb(palette.removed_text))
                    .child(format!("−{removed}")),
            )
            .child(
                render_pill(palette)
                    .id("settings")
                    .cursor_pointer()
                    .hover(|style| style.border_color(rgb(palette.accent)))
                    .on_click(
                        cx.listener(|view, _, window, cx| view.open_settings_modal(window, cx)),
                    )
                    .child("Settings"),
            )
    }

    fn render_attention_pill(&self, palette: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        render_pill(palette)
            .id("attention")
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(palette.accent)))
            .on_click(cx.listener(|view, _, window, cx| view.start_attention(window, cx)))
            .child("Attention")
            .when_some(self.attention_started, |pill, started| {
                pill.child(div().text_color(rgb(palette.accent)).with_animation(
                    "attention-spinner",
                    Animation::new(Duration::from_secs(1)).repeat(),
                    |spinner, delta| spinner.child(SPINNER_FRAMES[(delta * 4.) as usize % 4]),
                ))
                .child(
                    div()
                        .text_color(rgb(palette.text_muted))
                        .child(format!("{} s", started.elapsed().as_secs())),
                )
            })
    }
}

fn render_pill(palette: &Palette) -> gpui::Div {
    div()
        .flex_none()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(rgb(palette.surface))
        .border_1()
        .border_color(rgb(palette.border))
        .text_color(rgb(palette.text))
        .text_size(px(11.))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::parse_diff;

    fn format_file_diff(path: &str, added: &str) -> String {
        format!(
            "diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n-old\n+{added}\n"
        )
    }

    #[test]
    fn drops_viewed_marks_of_changed_files_only() {
        let old_files = parse_diff(
            &[
                format_file_diff("a.rs", "new"),
                format_file_diff("b.rs", "new"),
            ]
            .concat(),
        );
        let new_files = parse_diff(
            &[
                format_file_diff("0.rs", "new"),
                format_file_diff("a.rs", "new"),
                format_file_diff("b.rs", "newer"),
            ]
            .concat(),
        );
        let mut viewed = HashSet::from([SharedString::from("a.rs"), SharedString::from("b.rs")]);
        let mut collapsed = HashSet::from([
            SharedString::from("0.rs"),
            SharedString::from("a.rs"),
            SharedString::from("b.rs"),
        ]);
        drop_changed_viewed(&mut viewed, &mut collapsed, &old_files, &new_files);
        assert_eq!(viewed, HashSet::from([SharedString::from("a.rs")]));
        assert_eq!(
            collapsed,
            HashSet::from([SharedString::from("0.rs"), SharedString::from("a.rs")])
        );
    }
}
