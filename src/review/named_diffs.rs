use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use gpui::{Context, Entity, IntoElement, SharedString, Window};
use gpui_component::input::InputState;

use crate::attention::{AttentionScores, build_attention_scores};
use crate::button::{Segment, render_segmented};
use crate::diff::{FileDiff, LineRef};
use crate::drafts::{
    Drafts, drop_changed_viewed, find_viewed_files, locate_comment, remap_comments,
};
use crate::load::{Diff, Preview, Refs};
use crate::review::ReviewView;
use crate::review::attention_sort::AttentionSort;
use crate::review::comments::Comment;
use crate::review::threads::{PlacedThread, ReplyInputs, place_threads};
use crate::theme::Palette;

pub(super) struct ParkedDiff {
    refs: Refs,
    files: Arc<[FileDiff]>,
    previews: Vec<Option<Preview>>,
    sources: Arc<[Option<Preview>]>,
    origins: HashMap<(usize, usize), SharedString>,
    attention_scores: AttentionScores,
    attention_sort: AttentionSort,
    threads: Vec<PlacedThread>,
    comments: BTreeMap<LineRef, Comment>,
    viewed_files: HashSet<SharedString>,
    collapsed_files: HashSet<SharedString>,
}

#[derive(Clone, Copy)]
pub struct DiffParts<'a> {
    pub name: Option<&'a str>,
    pub active: bool,
    pub files: &'a [FileDiff],
    pub threads: &'a [PlacedThread],
    pub comments: &'a BTreeMap<LineRef, Comment>,
    pub viewed_files: &'a HashSet<SharedString>,
}

impl ReviewView {
    pub fn list_diffs(&self) -> impl Iterator<Item = DiffParts<'_>> {
        self.diff_names
            .iter()
            .zip(&self.parked_diffs)
            .map(|(name, parked)| {
                let name = name.as_deref();
                parked.as_ref().map_or_else(
                    || DiffParts {
                        name,
                        active: true,
                        files: &self.review.files,
                        threads: &self.threads,
                        comments: &self.comments,
                        viewed_files: &self.viewed_files,
                    },
                    |parked| DiffParts {
                        name,
                        active: false,
                        files: &parked.files,
                        threads: &parked.threads,
                        comments: &parked.comments,
                        viewed_files: &parked.viewed_files,
                    },
                )
            })
    }

    pub fn get_active_name(&self) -> Option<&str> {
        self.diff_names
            .get(self.active_diff)
            .and_then(Option::as_deref)
    }

    pub fn drop_sent_comments(&mut self, sent: &[BTreeMap<LineRef, Comment>]) {
        self.parked_diffs
            .iter_mut()
            .zip(sent)
            .for_each(|(parked, sent)| {
                let comments = match parked {
                    Some(parked) => &mut parked.comments,
                    None => &mut self.comments,
                };
                comments.retain(|anchor, comment| sent.get(anchor) != Some(comment));
            });
    }

    pub fn store_attention_scores(
        &mut self,
        index: usize,
        scores: AttentionScores,
        cx: &mut Context<Self>,
    ) {
        match self.parked_diffs.get_mut(index).and_then(Option::as_mut) {
            Some(parked) => {
                parked.attention_sort = parked.attention_sort.follow_new_scores(&scores);
                parked.attention_scores = scores;
            }
            None => {
                self.attention_scores = scores;
                self.attention_hovered = None;
                self.guided_section = None;
                self.sort_by_new_scores(cx);
            }
        }
    }

    pub(super) fn retain_thread_drafts(&mut self) {
        let open: HashMap<String, bool> = self
            .list_diffs()
            .flat_map(|parts| parts.threads.iter())
            .map(|placed| (placed.thread.id.clone(), !placed.thread.resolved))
            .collect();
        self.replies.retain(|id, _| open.contains_key(id));
        self.resolves.retain(|id| open.get(id) == Some(&true));
    }

    pub(super) fn replace_reply_input(
        &mut self,
        id: &str,
        inline: bool,
        input: &Entity<InputState>,
    ) {
        self.threads
            .iter_mut()
            .chain(
                self.parked_diffs
                    .iter_mut()
                    .flatten()
                    .flat_map(|parked| parked.threads.iter_mut()),
            )
            .filter(|placed| placed.thread.id == id)
            .for_each(|placed| {
                if inline {
                    placed.inline_reply = input.clone();
                } else {
                    placed.reply = input.clone();
                }
            });
    }

    pub(super) fn activate_diff(&mut self, index: usize) {
        let Some(parked) = self.parked_diffs.get_mut(index).and_then(Option::take) else {
            return;
        };
        self.active_diff = index;
        self.review.refs = parked.refs;
        self.review.files = parked.files;
        self.review.previews = parked.previews;
        self.review.sources = parked.sources;
        self.review.origins = parked.origins;
        self.attention_scores = parked.attention_scores;
        self.attention_sort = parked.attention_sort;
        self.guided_section = None;
        self.threads = parked.threads;
        self.comments = parked.comments;
        self.viewed_files = parked.viewed_files;
        self.collapsed_files = parked.collapsed_files;
    }

    fn park_active(&mut self) {
        let parked = ParkedDiff {
            refs: std::mem::take(&mut self.review.refs),
            files: std::mem::take(&mut self.review.files),
            previews: std::mem::take(&mut self.review.previews),
            sources: std::mem::take(&mut self.review.sources),
            origins: std::mem::take(&mut self.review.origins),
            attention_scores: std::mem::take(&mut self.attention_scores),
            attention_sort: std::mem::take(&mut self.attention_sort),
            threads: std::mem::take(&mut self.threads),
            comments: std::mem::take(&mut self.comments),
            viewed_files: std::mem::take(&mut self.viewed_files),
            collapsed_files: std::mem::take(&mut self.collapsed_files),
        };
        self.parked_diffs[self.active_diff] = Some(parked);
    }

    pub(super) fn switch_diff(&mut self, index: usize, cx: &mut Context<Self>) {
        if !self.parked_diffs.get(index).is_some_and(Option::is_some) {
            return;
        }
        self.save_editor(cx);
        self.park_active();
        self.activate_diff(index);
        self.flash = None;
        self.cursor = None;
        self.selection = None;
        self.text_selection = None;
        self.hovered_word = None;
        self.pending_reveal = None;
        self.attention_hovered = None;
        self.reset_file_state(cx);
        self.discard_full_list();
        self.update_search_matches(cx);
        self.replace_rows(self.build_rows());
        self.list_state.reset(self.rows.len());
        cx.notify();
    }

    pub(super) fn replace_diffs(
        &mut self,
        diffs: Vec<Diff>,
        next_active: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        self.park_active();
        let mut reply_inputs: ReplyInputs = self
            .parked_diffs
            .iter()
            .flatten()
            .flat_map(|parked| parked.threads.iter())
            .map(|placed| {
                (
                    placed.thread.id.clone(),
                    (placed.reply.clone(), placed.inline_reply.clone()),
                )
            })
            .collect();
        let mut previous: HashMap<Option<String>, ParkedDiff> =
            std::mem::take(&mut self.diff_names)
                .into_iter()
                .zip(std::mem::take(&mut self.parked_diffs))
                .filter_map(|(name, parked)| Some((name, parked?)))
                .collect();
        self.diff_names = diffs.iter().map(|diff| diff.name.clone()).collect();
        let (parked_diffs, dropped): (Vec<Option<ParkedDiff>>, Vec<usize>) = diffs
            .into_iter()
            .map(|diff| match previous.remove(&diff.name) {
                Some(mut parked) => {
                    let dropped =
                        refresh_parked_diff(&mut parked, diff, &mut reply_inputs, window, cx);
                    (Some(parked), dropped)
                }
                None => {
                    let (parked, _) = build_parked_diff(
                        diff,
                        Drafts::default(),
                        &mut reply_inputs,
                        &BTreeMap::new(),
                        window,
                        cx,
                    );
                    (Some(parked), 0)
                }
            })
            .unzip();
        self.parked_diffs = parked_diffs;
        self.activate_diff(next_active);
        self.retain_thread_drafts();
        dropped.into_iter().sum()
    }

    pub(super) fn render_diff_switch(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let segments = self
            .diff_names
            .iter()
            .enumerate()
            .map(|(index, name)| Segment {
                label: name.clone().unwrap_or_default().into(),
                selected: index == self.active_diff,
                on_click: Box::new(cx.listener(move |view, _, _, cx| view.switch_diff(index, cx))),
            })
            .collect();
        render_segmented("diff", segments, palette)
    }
}

pub(super) fn build_parked_diffs(
    diffs: Vec<Diff>,
    active: usize,
    drafts: Vec<Drafts>,
    reply_inputs: &mut ReplyInputs,
    viewed: &BTreeMap<String, u64>,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> (Vec<Option<ParkedDiff>>, Option<(LineRef, Comment)>) {
    let (parked_diffs, editors): (Vec<_>, Vec<_>) = diffs
        .into_iter()
        .zip(drafts)
        .enumerate()
        .map(|(index, (diff, drafts))| {
            let (mut parked, editor) =
                build_parked_diff(diff, drafts, reply_inputs, viewed, window, cx);
            if index == active {
                (Some(parked), editor)
            } else {
                parked
                    .comments
                    .extend(editor.filter(|(_, comment)| !comment.body.trim().is_empty()));
                (Some(parked), None)
            }
        })
        .unzip();
    (parked_diffs, editors.into_iter().flatten().next())
}

fn build_parked_diff(
    diff: Diff,
    drafts: Drafts,
    reply_inputs: &mut ReplyInputs,
    viewed: &BTreeMap<String, u64>,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> (ParkedDiff, Option<(LineRef, Comment)>) {
    let threads = place_threads(&diff.files, diff.threads, reply_inputs, window, cx);
    let viewed_files = find_viewed_files(viewed, &diff.files);
    let editor = drafts
        .editor
        .and_then(|draft| locate_comment(&diff.files, draft));
    let attention_scores = build_attention_scores(&diff.files, &diff.attention, &diff.steps);
    let parked = ParkedDiff {
        attention_sort: AttentionSort::default().follow_new_scores(&attention_scores),
        attention_scores,
        comments: drafts
            .comments
            .into_iter()
            .filter_map(|draft| locate_comment(&diff.files, draft))
            .collect(),
        refs: diff.refs,
        files: diff.files,
        previews: diff.previews,
        sources: diff.sources,
        origins: diff.origins,
        threads,
        collapsed_files: viewed_files.clone(),
        viewed_files,
    };
    (parked, editor)
}

fn refresh_parked_diff(
    parked: &mut ParkedDiff,
    diff: Diff,
    reply_inputs: &mut ReplyInputs,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> usize {
    let same_diff = parked.files == diff.files && parked.previews == diff.previews;
    let drafts = parked.comments.len();
    if !same_diff {
        parked.comments = remap_comments(
            &parked.files,
            &diff.files,
            std::mem::take(&mut parked.comments),
        );
        drop_changed_viewed(
            &mut parked.viewed_files,
            &mut parked.collapsed_files,
            &parked.files,
            &diff.files,
        );
    }
    parked.threads = place_threads(&diff.files, diff.threads, reply_inputs, window, cx);
    if !same_diff || !diff.attention.is_empty() || !diff.steps.is_empty() {
        parked.attention_scores = build_attention_scores(&diff.files, &diff.attention, &diff.steps);
    }
    if !same_diff {
        parked.attention_sort = parked
            .attention_sort
            .follow_new_scores(&parked.attention_scores);
    }
    parked.refs = diff.refs;
    parked.files = diff.files;
    parked.previews = diff.previews;
    parked.sources = diff.sources;
    parked.origins = diff.origins;
    drafts - parked.comments.len()
}
