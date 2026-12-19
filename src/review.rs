use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::iter::once;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use cpui::{Ui, Waker};

use crate::attention::AttentionScores;
use crate::diff::{DiffLine, FileDiff, Hunk, LineRef, find_gap, get_line_position};
use crate::drafts::{
    Drafts, describe_line, find_drafts_path, find_viewed_path, locate_comment, read_drafts,
    read_viewed, split_drafts,
};
use crate::highlight::{FileSpans, FullSource, HighlightedFile, spawn_highlighting};
use crate::load::{Loaded, Refs, Review, load_review};
use crate::review::attention_sort::AttentionSort;
use crate::review::collapse_slide::CollapseSlide;
use crate::review::comments::{Comment, CommentEditor, NotesUi};
use crate::review::dim::Dimming;
use crate::review::file_finder::FileFinder;
use crate::review::guided::GuidedUi;
use crate::review::named_diffs::{ParkedDiff, build_parked_diffs};
use crate::review::panel::PanelUi;
use crate::review::rows::DiffUi;
use crate::review::search_bar::SearchBar;
use crate::review::selection::{Selection, TextSelection};
use crate::review::settings_modal::SettingsModal;
use crate::review::threads::PlacedThread;
use crate::review::title_strip::{ChromeUi, format_window_title};
use crate::review::tree_card::{FlatTree, TreeUi, build_file_tree};
use crate::settings::get_settings;
use crate::submit::SubmitOutcome;
use crate::theme::{self, rgb};
use crate::tree::TreeNode;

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
mod submit_modal;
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
const COMMENT_MAX_ROWS: u32 = 12;
const PULSE_DURATION: Duration = Duration::from_millis(600);

pub struct Commands {
    pub load: Option<String>,
    pub submit: Option<String>,
    pub stdout: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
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

#[derive(Clone, Copy, PartialEq)]
enum RowScroll {
    Top(usize, f32),
    Reveal(usize),
}

#[derive(Default)]
struct DiffScroll {
    top: usize,
    top_offset: f32,
    viewport: f32,
    visible: Range<usize>,
    request: Option<RowScroll>,
}

#[derive(Clone, PartialEq, Eq)]
pub enum FocusTarget {
    CommentEditor,
    Reply { thread: String, inline: bool },
    Search,
    FileFinder,
    Settings,
    Submit,
}

#[derive(Default)]
pub struct ReplyBox {
    pub panel: String,
    pub inline: String,
}

pub enum TaskResult {
    Reloaded(Result<Loaded, String>),
    Submitted(SubmitOutcome),
    Highlighted(u64, HighlightedFile),
}

pub struct Tasks {
    sender: Sender<TaskResult>,
    receiver: Receiver<TaskResult>,
    waker: Waker,
    generation: Arc<AtomicU64>,
}

impl Tasks {
    fn new(waker: Waker) -> Self {
        let (sender, receiver) = channel();
        Self {
            sender,
            receiver,
            waker,
            generation: Arc::default(),
        }
    }

    pub fn spawn(&self, work: impl FnOnce() -> TaskResult + Send + 'static) {
        let send = self.build_sender();
        thread::spawn(move || send(work()));
    }

    fn build_sender(&self) -> impl Fn(TaskResult) -> bool + Send + Clone + 'static {
        let sender = self.sender.clone();
        let waker = self.waker.clone();
        move |result| {
            let sent = sender.send(result).is_ok();
            waker.wake();
            sent
        }
    }

    fn restart_highlighting(&self) {
        self.generation.fetch_add(1, Ordering::Relaxed);
    }

    fn build_highlight_sink(&self) -> impl Fn(HighlightedFile) -> bool + Send + Clone + 'static {
        let generation = self.generation.load(Ordering::Relaxed);
        let current = self.generation.clone();
        let send = self.build_sender();
        move |highlighted| {
            current.load(Ordering::Relaxed) == generation
                && send(TaskResult::Highlighted(generation, highlighted))
        }
    }

    fn is_current(&self, generation: u64) -> bool {
        self.generation.load(Ordering::Relaxed) == generation
    }

    fn take_results(&self) -> Vec<TaskResult> {
        self.receiver.try_iter().collect()
    }
}

pub struct ReviewView {
    pub commands: Commands,
    pub review: Review,
    pub rows: Vec<Row>,
    file_ranks: Vec<usize>,
    diff_scroll: DiffScroll,
    pub comments: BTreeMap<LineRef, Comment>,
    pub editor: Option<CommentEditor>,
    selection: Option<Selection>,
    text_selection: Option<TextSelection>,
    command_held: bool,
    hovered_word: Option<(LineRef, Range<usize>)>,
    pub submit_modal: Option<String>,
    settings_modal: Option<SettingsModal>,
    flash: Option<LineRef>,
    flash_count: usize,
    flash_until: Option<Instant>,
    cursor: Option<LineRef>,
    pending_reveal: Option<usize>,
    pub sending: bool,
    loading: bool,
    pub attention_scores: AttentionScores,
    attention_sort: AttentionSort,
    pub attention_hovered: Option<usize>,
    pub selected_event: usize,
    pub selected_output: usize,
    pub error: Option<String>,
    pub threads: Vec<PlacedThread>,
    pub replies: BTreeMap<String, String>,
    pub resolves: BTreeSet<String>,
    pub reply_boxes: HashMap<String, ReplyBox>,
    tree: Vec<TreeNode>,
    flat_tree: FlatTree,
    collapsed_folders: HashSet<String>,
    collapsed_files: HashSet<Arc<str>>,
    pub viewed_files: HashSet<Arc<str>>,
    tree_visible: bool,
    tree_width: f32,
    guided_open_sections: BTreeSet<usize>,
    guided_closed_sections: BTreeSet<usize>,
    guided_hovered_header: Option<(&'static str, usize)>,
    guided_followed_file: Option<usize>,
    panel_width: f32,
    pub highlights: Vec<Option<FileSpans>>,
    pub full_sources: Vec<Option<FullSource>>,
    expanded_gaps: HashMap<(usize, usize), (u32, u32)>,
    highlight_requested: HashSet<usize>,
    row_tops: Rc<[f32]>,
    search: SearchBar,
    file_finder: FileFinder,
    pub drafts_path: Option<PathBuf>,
    pub viewed_path: Option<PathBuf>,
    dimming: Dimming,
    comment_focused: bool,
    expanded_threads: HashSet<String>,
    diff_names: Vec<Option<String>>,
    active_diff: usize,
    parked_diffs: Vec<Option<ParkedDiff>>,
    collapse_slide: Option<CollapseSlide>,
    pub focus_request: Option<FocusTarget>,
    pub tasks: Tasks,
    pub quit_requested: bool,
    chrome_ui: ChromeUi,
    tree_ui: TreeUi,
    diff_ui: DiffUi,
    notes_ui: NotesUi,
    guided_ui: GuidedUi,
    panel_ui: PanelUi,
}

impl ReviewView {
    pub fn new(commands: Commands, loaded: Loaded, waker: Waker) -> Self {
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
        let Drafts {
            replies,
            reply_boxes,
            resolves,
            message,
            ..
        } = shared;
        let (parked_diffs, editor) = build_parked_diffs(diffs, selected, diff_drafts, &viewed);
        let mut view = Self {
            commands,
            tree: Vec::new(),
            flat_tree: FlatTree::default(),
            highlights: Vec::new(),
            full_sources: Vec::new(),
            expanded_gaps: HashMap::new(),
            highlight_requested: HashSet::new(),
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
            diff_scroll: DiffScroll::default(),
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
            flash_until: None,
            cursor: None,
            pending_reveal: None,
            sending: false,
            loading: false,
            selected_event: 0,
            selected_output: 0,
            error: None,
            threads: Vec::new(),
            replies,
            resolves,
            reply_boxes: reply_boxes
                .into_iter()
                .map(|(id, panel)| {
                    (
                        id,
                        ReplyBox {
                            panel,
                            inline: String::new(),
                        },
                    )
                })
                .collect(),
            collapsed_folders: HashSet::new(),
            collapsed_files: HashSet::new(),
            viewed_files: HashSet::new(),
            tree_visible: true,
            tree_width: TREE_WIDTH,
            guided_open_sections: BTreeSet::new(),
            guided_closed_sections: BTreeSet::new(),
            guided_hovered_header: None,
            guided_followed_file: None,
            panel_width: PANEL_WIDTH,
            search: SearchBar::default(),
            file_finder: FileFinder::default(),
            dimming: Dimming::default(),
            comment_focused: false,
            expanded_threads: HashSet::new(),
            drafts_path,
            viewed_path,
            diff_names,
            active_diff: selected,
            parked_diffs,
            collapse_slide: None,
            focus_request: None,
            tasks: Tasks::new(waker),
            quit_requested: false,
            chrome_ui: ChromeUi::default(),
            tree_ui: TreeUi::default(),
            diff_ui: DiffUi::default(),
            notes_ui: NotesUi::default(),
            guided_ui: GuidedUi::default(),
            panel_ui: PanelUi::default(),
        };
        view.activate_diff(selected);
        view.retain_thread_drafts();
        view.reset_file_state();
        view.reset_rows();
        view.restore_drafts(editor, message);
        view
    }

    pub fn ui(&mut self, ui: &mut Ui<'_>) {
        self.tasks
            .take_results()
            .into_iter()
            .for_each(|result| self.apply_task(result));
        self.tick(ui);
        ui.set_title(format_window_title(&self.review.title));
        self.follow_guided_top_file();
        self.open_reached_next_step();
        if let Some(row) = self.pending_reveal.take() {
            self.reveal_row(row);
        }
        self.highlight_visible_files();
        let palette = theme::get_palette(ui);
        ui.column()
            .fill()
            .bg(rgb(palette.window))
            .text_color(rgb(palette.text))
            .text_size(theme::BODY_SIZE)
            .children(|ui| {
                title_strip::show(self, ui);
                ui.row()
                    .fill()
                    .items_stretch()
                    .px(theme::GAP)
                    .pb(theme::GAP)
                    .children(|ui| self.show_cards(ui));
            });
        title_strip::show_overflow_menu(self, ui);
        submit_modal::show(self, ui);
        file_finder::show(self, ui);
        settings_modal::show(self, ui);
        review_keys::handle_actions(self, ui);
        if self.quit_requested {
            ui.quit();
        }
    }

    fn show_cards(&mut self, ui: &mut Ui<'_>) {
        if !self.tree_visible {
            return self.show_main_columns(ui);
        }
        let mut tree_width = self.tree_width;
        ui.resizable(&mut tree_width)
            .min(TREE_MIN_WIDTH)
            .min_rest(DIFF_MIN_WIDTH + PANEL_MIN_WIDTH)
            .first(|ui| self.show_side_column(ui))
            .second(|ui| self.show_main_columns(ui));
        self.tree_width = tree_width;
    }

    fn show_side_column(&mut self, ui: &mut Ui<'_>) {
        if self.is_guided() {
            guided::show_panel(self, ui);
        } else {
            tree_card::show(self, ui);
        }
    }

    fn show_main_columns(&mut self, ui: &mut Ui<'_>) {
        let mut panel_width = self.panel_width;
        ui.resizable(&mut panel_width)
            .size_second()
            .min(PANEL_MIN_WIDTH)
            .min_rest(DIFF_MIN_WIDTH)
            .first(|ui| self.show_diff_card(ui))
            .second(|ui| panel::show(self, ui));
        self.panel_width = panel_width;
    }

    fn show_diff_card(&mut self, ui: &mut Ui<'_>) {
        let palette = theme::get_palette(ui);
        ui.column()
            .fill()
            .bg(rgb(palette.card))
            .rounded(theme::CARD_RADIUS)
            .overflow_hidden()
            .children(|ui| {
                if self.search.visible {
                    search_bar::show(self, ui);
                }
                rows::show_diff(self, ui);
            });
    }

    fn tick(&mut self, ui: &mut Ui<'_>) {
        if self.flash_until.is_some_and(|until| is_due(ui, until)) {
            self.flash = None;
            self.flash_until = None;
        }
        self.tick_search(ui);
        self.advance_collapse_slide(ui);
    }

    fn apply_task(&mut self, result: TaskResult) {
        match result {
            TaskResult::Reloaded(result) => self.apply_load(result),
            TaskResult::Submitted(outcome) => self.finish_submit(outcome),
            TaskResult::Highlighted(generation, highlighted) => {
                self.apply_highlighting(generation, highlighted)
            }
        }
    }

    fn apply_highlighting(&mut self, generation: u64, highlighted: HighlightedFile) {
        if !self.tasks.is_current(generation) {
            return;
        }
        let HighlightedFile {
            file,
            spans,
            full_source,
        } = highlighted;
        if spans.is_some() {
            self.highlights[file] = spans;
        }
        if full_source.is_some() {
            self.full_sources[file] = full_source;
            self.sync_rows();
        }
    }

    fn request_scroll(&mut self, scroll: RowScroll) {
        self.diff_scroll.request = Some(scroll);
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

    fn toggle_file_collapsed(&mut self, file: usize) {
        let collapsed = !self.collapsed_files.contains(&self.review.files[file].path);
        self.set_file_collapsed_animated(file, collapsed);
    }

    fn toggle_file_viewed(&mut self, file: usize) {
        let path = self.review.files[file].path.clone();
        let viewed = !self.viewed_files.remove(&path);
        if viewed {
            self.viewed_files.insert(path);
        }
        self.set_file_collapsed_animated(file, viewed);
        self.save_viewed();
    }

    fn set_file_collapsed(&mut self, file: usize, collapsed: bool) {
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
            self.save_editor();
        }
        let top = self.diff_scroll.top;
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
            self.request_scroll(RowScroll::Top(header, 0.));
        }
    }

    fn find_top_header(&self) -> Option<(usize, usize)> {
        let file = self.get_owning_file(*self.rows.get(self.diff_scroll.top)?);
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

    fn expand_gap(&mut self, file: usize, gap: usize, direction: Direction) {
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
    }

    fn open_in_editor(&mut self, anchor: LineRef) {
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
                thread::spawn(move || child.wait());
            }
            Err(error) => {
                self.error = Some(format!("cannot run {}: {error}", get_settings().editor))
            }
        }
    }

    fn expand_to_line(&mut self, anchor: LineRef) -> Option<usize> {
        self.expand_file_section(anchor.file);
        self.set_file_collapsed(anchor.file, false);
        self.find_row(Row::Line(anchor))
    }

    fn scroll_to_line(&mut self, anchor: LineRef) {
        if let Some(row) = self.expand_to_line(anchor) {
            self.pending_reveal = Some(row);
        }
    }

    fn pulse_line(&mut self, anchor: LineRef) {
        let Some(row) = self.expand_to_line(anchor) else {
            return;
        };
        self.request_scroll(RowScroll::Top(row.saturating_sub(REVEAL_CONTEXT_ROWS), 0.));
        self.flash = Some(anchor);
        self.flash_count = self.flash_count.wrapping_add(1);
        self.flash_until = Some(Instant::now() + PULSE_DURATION);
    }

    fn reload(&mut self) {
        if self.loading {
            return;
        }
        let Some(command) = self.commands.load.clone() else {
            return;
        };
        self.loading = true;
        self.error = None;
        self.tasks
            .spawn(move || TaskResult::Reloaded(load_review(&command, &|_| {})));
    }

    pub fn sync_rows(&mut self) {
        self.replace_rows(self.build_rows());
    }

    fn replace_rows(&mut self, rows: Vec<Row>) {
        self.rows = rows;
        self.file_ranks = row_model::build_file_ranks(&self.rows, self.review.files.len());
        self.row_tops = self.build_row_tops();
    }

    fn reveal_row(&mut self, row: usize) {
        if !self.search.filtering && self.is_row_in_reach(row) {
            self.request_scroll(RowScroll::Reveal(row));
        } else if !self.is_row_visible(row) {
            self.request_scroll(RowScroll::Top(row.saturating_sub(REVEAL_CONTEXT_ROWS), 0.));
        }
    }

    fn is_row_visible(&self, row: usize) -> bool {
        self.diff_scroll.visible.contains(&row)
    }

    fn reset_rows(&mut self) {
        self.replace_rows(self.build_rows());
        self.request_scroll(RowScroll::Top(0, 0.));
    }

    fn reset_file_state(&mut self) {
        self.tree = build_file_tree(&self.review.files);
        self.highlights = self.review.files.iter().map(|_| None).collect();
        self.full_sources = self.review.files.iter().map(|_| None).collect();
        self.expanded_gaps = HashMap::new();
        self.highlight_requested = HashSet::new();
        self.tasks.restart_highlighting();
        if !self.review.folder {
            spawn_highlighting(
                self.review.files.clone(),
                self.review.sources.clone(),
                self.tasks.build_highlight_sink(),
            );
        }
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

    fn apply_load(&mut self, result: Result<Loaded, String>) {
        self.loading = false;
        match result {
            Ok(loaded) => self.apply_review(loaded),
            Err(error) => self.error = Some(error),
        }
    }

    fn apply_review(&mut self, loaded: Loaded) {
        self.save_editor();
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
        let dropped = self.replace_diffs(diffs, next_active);
        if dropped > 0 {
            self.error = Some(format!(
                "{dropped} draft comment(s) dropped: their lines left the diff"
            ));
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
        self.review.title = title;
        self.review.mode = mode;
        self.review.viewer = viewer;
        self.review.folder = folder;
        if same_diff {
            self.refresh_tree_rows();
            self.sync_rows();
        } else {
            self.reset_file_state();
            self.discard_full_list();
            self.update_search_matches();
            self.reset_rows();
        }
        self.save_viewed();
        self.save_drafts();
    }
}

fn is_due(ui: &mut Ui<'_>, deadline: Instant) -> bool {
    deadline
        .checked_duration_since(Instant::now())
        .is_none_or(|left| {
            ui.request_repaint_after(left);
            false
        })
}

pub fn slice_lines(files: &[FileDiff], start: LineRef, anchor: LineRef) -> &[DiffLine] {
    &files[anchor.file].hunks[anchor.hunk].lines[start.line..=anchor.line]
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
