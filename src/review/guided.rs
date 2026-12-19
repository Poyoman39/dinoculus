use std::cmp::Ordering;
use std::collections::HashSet;
use std::iter::once;

use gpui::{
    AnyElement, AnyView, App, Context, Div, FontWeight, IntoElement, ListOffset, ParentElement,
    Pixels, SharedString, Stateful, Styled, Window, div, prelude::*, px, rgb, rgba,
};
use gpui_component::tooltip::Tooltip;

use crate::attention::ReviewStep;
use crate::button::ButtonSize;
use crate::diff::{FileDiff, find_file_index};
use crate::review::rows::{render_collapse_chevron, render_viewed_button};
use crate::review::{ResizedCard, ReviewView, Row, render_resize_handle};
use crate::scrollbar::SCROLLBAR_GUTTER;
use crate::text_zoom::scaled_px;
use crate::theme::{self, Palette};

pub struct GuidedSection {
    label: SharedString,
    why: Option<SharedString>,
    files: Vec<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct PinnedStep {
    pub(super) file: usize,
    pub(super) height: Pixels,
    pub(super) next_row: Option<usize>,
}

struct StepEntry<'a> {
    rank: usize,
    group: Option<&'a str>,
    why: Option<&'a str>,
    label: Option<&'a str>,
    files: Vec<usize>,
}

const STEP_KINDS: [(&str, &str); 12] = [
    ("contract", "Contract"),
    ("usage", "Usage"),
    ("core", "Core"),
    ("ai", "AI rules & skills"),
    ("data", "Data"),
    ("removed", "Removed"),
    ("mechanical", "Mechanical"),
    ("tests", "Tests"),
    ("config", "Config"),
    ("docs", "Docs"),
    ("translations", "Translations"),
    ("generated", "Generated"),
];

const DIMMED_GROUP_OPACITY: f32 = 0.45;
const TOOLTIP_WIDTH: f32 = 320.;

fn get_step_rank(step: &str) -> usize {
    STEP_KINDS
        .iter()
        .position(|(kind, _)| *kind == step)
        .unwrap_or(STEP_KINDS.len())
}

fn get_step_label(rank: usize) -> &'static str {
    STEP_KINDS.get(rank).map_or("Other", |(_, label)| label)
}

pub fn build_guided_sections(files: &[FileDiff], steps: &[ReviewStep]) -> Vec<GuidedSection> {
    if steps.is_empty() {
        return Vec::new();
    }
    let mut ordered: Vec<&ReviewStep> = steps.iter().collect();
    ordered.sort_by_key(|step| get_step_rank(&step.step));
    let mut listed = HashSet::new();
    let listed_entries: Vec<StepEntry> = ordered
        .into_iter()
        .map(|step| StepEntry {
            rank: get_step_rank(&step.step),
            group: step.group.as_deref(),
            why: step.why.as_deref(),
            label: step.label.as_deref(),
            files: step
                .files
                .iter()
                .filter_map(|path| find_file_index(files, path))
                .filter(|file| listed.insert(*file))
                .collect(),
        })
        .collect();
    let unlisted = StepEntry {
        rank: STEP_KINDS.len(),
        group: None,
        why: None,
        label: None,
        files: (0..files.len())
            .filter(|file| !listed.contains(file))
            .collect(),
    };
    let entries: Vec<StepEntry> = listed_entries
        .into_iter()
        .chain(once(unlisted))
        .filter(|entry| !entry.files.is_empty())
        .collect();
    entries
        .chunk_by(|previous, next| previous.rank == next.rank)
        .enumerate()
        .flat_map(|(index, siblings)| {
            let number = index + 1;
            let title = siblings[0]
                .label
                .unwrap_or_else(|| get_step_label(siblings[0].rank))
                .to_uppercase();
            let single = siblings.len() == 1 && siblings[0].group.is_none();
            siblings
                .iter()
                .enumerate()
                .map(move |(position, entry)| GuidedSection {
                    label: if single {
                        format!("{number} · {title}")
                    } else {
                        format!(
                            "{number}.{} · {title}{}",
                            position + 1,
                            entry
                                .group
                                .map(|group| format!(" — {group}"))
                                .unwrap_or_default()
                        )
                    }
                    .into(),
                    why: entry.why.map(|why| why.to_string().into()),
                    files: entry.files.clone(),
                })
        })
        .collect()
}

fn get_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

pub(crate) fn build_why_tooltip(
    why: SharedString,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |window, cx| {
        let why = why.clone();
        Tooltip::element(move |_, _| {
            div()
                .w(scaled_px(TOOLTIP_WIDTH))
                .py(scaled_px(2.))
                .child(why.clone())
        })
        .build(window, cx)
    }
}

const PANEL_HEADER_SIZE: f32 = 9.;
const DIFF_HEADER_SIZE: f32 = 11.;
const GROUP_ROW_INSET: f32 = 4.;
pub(super) const BUTTON_INSET: f32 = 5.;
const GROUP_CHEVRON_BOX: f32 = 16.;
const COMPACT_BUTTON_HEIGHT: f32 = 18.;
const STEP_WHY_HEIGHT: f32 = 18.;

impl ReviewView {
    fn render_section_header(
        &self,
        prefix: &'static str,
        section: usize,
        chevron: Option<bool>,
        size: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hovered = self.guided_hovered_header == Some((prefix, section));
        div()
            .id(SharedString::from(format!("{prefix}-{section}")))
            .flex()
            .items_center()
            .gap_2()
            .px_1p5()
            .cursor_pointer()
            .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                view.hover_section_header(prefix, section, *hovered, cx)
            }))
            .text_size(scaled_px(size))
            .line_height(scaled_px(size + 4.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(if hovered {
                palette.text
            } else {
                palette.text_muted
            }))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_1()
                    .when_some(chevron, |title, collapsed| {
                        title.child(
                            render_collapse_chevron(collapsed, palette)
                                .text_color(rgb(if hovered {
                                    palette.text
                                } else {
                                    palette.text_faint
                                }))
                                .size(scaled_px(GROUP_CHEVRON_BOX))
                                .line_height(scaled_px(GROUP_CHEVRON_BOX)),
                        )
                    })
                    .child(self.attention_scores.sections[section].label.clone()),
            )
            .child(div().flex_1().min_w_0().h(px(1.)).bg(rgb(palette.border)))
    }

    fn hover_section_header(
        &mut self,
        prefix: &'static str,
        section: usize,
        hovered: bool,
        cx: &mut Context<Self>,
    ) {
        let next = if hovered {
            Some((prefix, section))
        } else {
            self.guided_hovered_header
                .filter(|current| *current != (prefix, section))
        };
        if next != self.guided_hovered_header {
            self.guided_hovered_header = next;
            cx.notify();
        }
    }

    pub(super) fn follow_guided_top_file(&mut self) {
        let top = self.get_top_file();
        if !self.is_guided() || top == self.guided_followed_file {
            return;
        }
        self.guided_followed_file = top;
        if let Some(section) = top.and_then(|file| self.find_file_section(file)) {
            self.guided_scroll.scroll_to_item(section);
        }
    }

    pub(super) fn open_reached_next_step(&mut self, cx: &mut Context<Self>) {
        let Some(next) = self
            .guided_open_sections
            .last()
            .map(|last| last + 1)
            .filter(|next| !self.guided_closed_sections.contains(next))
        else {
            return;
        };
        let Some(end_row) = self
            .build_section_files()
            .get(next)
            .and_then(|files| files.first())
            .and_then(|file| self.find_row(Row::Step(*file)))
            .map(|next_row| next_row - 1)
        else {
            return;
        };
        let end_visible = self.is_row_in_reach(end_row)
            && self
                .list_state
                .bounds_for_item(end_row)
                .is_some_and(|bounds| {
                    bounds.bottom() <= self.list_state.viewport_bounds().bottom()
                });
        if end_visible {
            self.guided_open_sections.insert(next);
            self.sync_rows();
            cx.notify();
        }
    }

    fn get_section_why(&self, section: usize) -> Option<SharedString> {
        self.attention_scores.sections[section].why.clone()
    }

    fn get_step_height(&self, section: usize) -> Pixels {
        let why_height = self.attention_scores.sections[section]
            .why
            .as_ref()
            .map_or(0., |_| STEP_WHY_HEIGHT);
        scaled_px(BUTTON_INSET + COMPACT_BUTTON_HEIGHT + why_height)
    }

    pub(super) fn find_pinned_step(&self) -> Option<PinnedStep> {
        let top_row = *self
            .rows
            .get(self.list_state.logical_scroll_top().item_ix)?;
        let top_file = self.get_owning_file(top_row);
        let section_files = self.build_section_files();
        let section = section_files
            .iter()
            .position(|files| files.contains(&top_file))
            .filter(|section| self.guided_open_sections.contains(section))?;
        let files = &section_files[section];
        Some(PinnedStep {
            file: *files.first()?,
            height: self.get_step_height(section),
            next_row: section_files[section + 1..]
                .iter()
                .find_map(|files| files.first())
                .and_then(|file| self.find_row(Row::Step(*file))),
        })
    }

    fn get_attention_key(&self, file: usize) -> (bool, Option<f32>) {
        (self.has_flagged_lines(file), self.get_max_hunk_score(file))
    }

    fn build_section_files(&self) -> Vec<Vec<usize>> {
        self.attention_scores
            .sections
            .iter()
            .map(|section| {
                let mut files = section.files.clone();
                files.sort_by(|a, b| {
                    self.get_attention_key(*b)
                        .partial_cmp(&self.get_attention_key(*a))
                        .unwrap_or(Ordering::Equal)
                });
                files
            })
            .collect()
    }

    pub(super) fn list_guided_order(&self) -> Option<Vec<usize>> {
        self.is_guided()
            .then(|| self.build_section_files().into_iter().flatten().collect())
    }

    pub(super) fn build_guided_diff_rows(
        &self,
        build_file_rows: impl Fn(usize) -> Vec<Row>,
    ) -> Option<Vec<Row>> {
        self.is_guided().then(|| {
            self.build_section_files()
                .iter()
                .enumerate()
                .flat_map(|(section, files)| {
                    let body: Vec<Row> = if self.is_section_expanded(section) {
                        files
                            .iter()
                            .flat_map(|file| build_file_rows(*file))
                            .collect()
                    } else {
                        Vec::new()
                    };
                    files
                        .first()
                        .copied()
                        .map(Row::Step)
                        .into_iter()
                        .chain(body)
                })
                .collect()
        })
    }

    fn find_section_starting_at(&self, file: usize) -> Option<usize> {
        self.build_section_files()
            .iter()
            .position(|files| files.first() == Some(&file))
    }

    fn find_file_section(&self, file: usize) -> Option<usize> {
        self.build_section_files()
            .iter()
            .position(|files| files.contains(&file))
    }

    fn is_section_viewed(&self, files: &[usize]) -> bool {
        self.count_viewed(files) == files.len()
    }

    fn count_viewed(&self, files: &[usize]) -> usize {
        files
            .iter()
            .filter(|file| self.viewed_files.contains(&self.review.files[**file].path))
            .count()
    }

    fn count_comments(&self, files: &[usize]) -> usize {
        let thread_count = self
            .threads
            .iter()
            .filter(|placed| !placed.thread.resolved)
            .filter(|placed| placed.file.is_some_and(|file| files.contains(&file)))
            .count();
        let draft_count = self
            .comments
            .keys()
            .filter(|line| files.contains(&line.file))
            .count();
        thread_count + draft_count
    }

    fn toggle_section_viewed(&mut self, section: usize, cx: &mut Context<Self>) {
        let files = self.build_section_files().swap_remove(section);
        let viewed = !self.is_section_viewed(&files);
        let changed: Vec<usize> = files
            .into_iter()
            .filter(|file| self.viewed_files.contains(&self.review.files[*file].path) != viewed)
            .collect();
        changed.into_iter().fold(cx, |cx, file| {
            self.toggle_file_viewed(file, cx);
            cx
        });
    }

    fn is_section_expanded(&self, section: usize) -> bool {
        self.guided_open_sections.contains(&section)
    }

    fn is_section_dimmed(&self, section: usize) -> bool {
        !self.guided_open_sections.is_empty() && !self.is_section_expanded(section)
    }

    fn toggle_section(&mut self, section: usize, cx: &mut Context<Self>) {
        if !self.guided_open_sections.remove(&section) {
            return self.activate_section(section, cx);
        }
        self.guided_closed_sections.insert(section);
        self.reveal_section(section, cx);
    }

    fn activate_section(&mut self, section: usize, cx: &mut Context<Self>) {
        self.guided_open_sections.insert(section);
        self.reveal_section(section, cx);
    }

    fn reveal_section(&mut self, section: usize, cx: &mut Context<Self>) {
        self.apply_file_order();
        if let Some(row) = self.build_section_files()[section]
            .first()
            .and_then(|file| self.find_row(Row::Step(*file)))
        {
            self.list_state.scroll_to(ListOffset {
                item_ix: row,
                offset_in_item: px(0.),
            });
        }
        cx.notify();
    }

    pub(super) fn expand_file_section(&mut self, file: usize) {
        if let Some(section) = self.find_file_section(file).filter(|_| self.is_guided())
            && self.guided_open_sections.insert(section)
        {
            self.apply_file_order();
        }
    }

    pub(super) fn reveal_guided_file(&mut self, file: usize, cx: &mut Context<Self>) {
        self.expand_file_section(file);
        self.reveal_file(file, cx);
    }

    pub(super) fn render_step_row(
        &self,
        file: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(section) = self.find_section_starting_at(file) else {
            return div().into_any_element();
        };
        let files = self.build_section_files().swap_remove(section);
        let viewed_count = self.count_viewed(&files);
        let all_viewed = viewed_count == files.len();
        let comment_count = self.count_comments(&files);
        let collapsed = !self.is_section_expanded(section);
        let dimmed = self.is_section_dimmed(section);
        let file_rows = collapsed.then(|| {
            div()
                .pl(scaled_px(GROUP_CHEVRON_BOX))
                .pb_1()
                .when(dimmed, |rows| rows.opacity(DIMMED_GROUP_OPACITY))
                .children(files.iter().map(|file| {
                    self.render_guided_file_row(
                        self.review.files[*file].path.clone(),
                        *file,
                        None,
                        palette,
                        cx,
                    )
                }))
        });
        div()
            .pt(scaled_px(BUTTON_INSET))
            .pl(px(GROUP_ROW_INSET))
            .pr(px(SCROLLBAR_GUTTER))
            .child(
                self.render_section_header(
                    "diff-section",
                    section,
                    Some(collapsed),
                    DIFF_HEADER_SIZE,
                    palette,
                    cx,
                )
                .when(dimmed, |header| header.opacity(DIMMED_GROUP_OPACITY))
                .pl_0()
                .on_click(cx.listener(move |view, _, _, cx| view.toggle_section(section, cx)))
                .when(comment_count > 0, |header| {
                    header.child(
                        div()
                            .flex_none()
                            .h(scaled_px(COMPACT_BUTTON_HEIGHT))
                            .flex()
                            .items_center()
                            .text_size(scaled_px(11.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(match comment_count {
                                1 => "1 comment".to_string(),
                                count => format!("{count} comments"),
                            }),
                    )
                })
                .map(|header| {
                    let label = format!("{viewed_count}/{} viewed", files.len());
                    if collapsed {
                        return header.child(
                            div()
                                .flex_none()
                                .h(scaled_px(COMPACT_BUTTON_HEIGHT))
                                .flex()
                                .items_center()
                                .text_size(scaled_px(11.))
                                .font_weight(FontWeight::MEDIUM)
                                .when(all_viewed, |label| {
                                    label.text_color(rgb(palette.added_text))
                                })
                                .child(label),
                        );
                    }
                    header.child(
                        render_viewed_button(
                            SharedString::from(format!("viewed-section-{section}")),
                            ButtonSize::Compact,
                            all_viewed,
                            label,
                            palette,
                        )
                        .flex_none()
                        .when(all_viewed, |button| {
                            button.text_color(rgb(palette.added_text))
                        })
                        .on_click(cx.listener(move |view, _, _, cx| {
                            cx.stop_propagation();
                            view.toggle_section_viewed(section, cx)
                        })),
                    )
                }),
            )
            .when_some(self.get_section_why(section), |row, why| {
                row.child(
                    div()
                        .id(("diff-section-why", section))
                        .pl(scaled_px(GROUP_CHEVRON_BOX + 4.))
                        .cursor_pointer()
                        .when(dimmed, |why| why.opacity(DIMMED_GROUP_OPACITY))
                        .truncate()
                        .text_size(scaled_px(11.))
                        .line_height(scaled_px(STEP_WHY_HEIGHT))
                        .text_color(rgb(palette.text_faint))
                        .on_click(
                            cx.listener(move |view, _, _, cx| view.toggle_section(section, cx)),
                        )
                        .child(why),
                )
            })
            .children(file_rows)
            .into_any_element()
    }

    fn render_guided_file_row(
        &self,
        name: SharedString,
        file: usize,
        current: Option<usize>,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let base = div()
            .id(("guided-row", file))
            .flex()
            .items_center()
            .px_1p5()
            .rounded_lg()
            .border_1()
            .border_color(rgba(theme::TRANSPARENT))
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| view.reveal_guided_file(file, cx)));
        self.render_file_row(base, &name, file, current, palette, cx)
    }

    pub(super) fn render_guided_panel(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let section_files = self.build_section_files();
        let current = self.get_top_file();
        let rows: Vec<AnyElement> = section_files
            .iter()
            .enumerate()
            .map(|(section, files)| {
                let header = self
                    .render_section_header(
                        "tree-section",
                        section,
                        None,
                        PANEL_HEADER_SIZE,
                        palette,
                        cx,
                    )
                    .when_some(self.get_section_why(section), |header, why| {
                        header.tooltip(build_why_tooltip(why))
                    })
                    .mt(px(if section == 0 { 4. } else { 12. }))
                    .mb(px(2.))
                    .on_click(cx.listener(move |view, _, _, cx| view.activate_section(section, cx)))
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::NORMAL)
                            .when(self.is_section_viewed(files), |counter| {
                                counter.text_color(rgb(palette.added_text))
                            })
                            .child(format!("{}/{}", self.count_viewed(files), files.len())),
                    )
                    .into_any_element();
                let file_rows: Vec<AnyElement> = files
                    .iter()
                    .map(|file| {
                        self.render_guided_file_row(
                            get_name(&self.review.files[*file].path).to_string().into(),
                            *file,
                            current,
                            palette,
                            cx,
                        )
                    })
                    .collect();
                div()
                    .when(self.is_section_dimmed(section), |group| {
                        group
                            .opacity(DIMMED_GROUP_OPACITY)
                            .hover(|style| style.opacity(1.))
                    })
                    .children(once(header).chain(file_rows))
                    .into_any_element()
            })
            .collect();
        div()
            .flex_none()
            .relative()
            .w(px(self.tree_width))
            .h_full()
            .flex()
            .flex_col()
            .child(
                render_resize_handle(ResizedCard::Tree, cx)
                    .absolute()
                    .top_0()
                    .right_0(),
            )
            .child(
                div()
                    .id("guided-panel")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.guided_scroll)
                    .pr(px(theme::GAP))
                    .pb_2()
                    .children(rows),
            )
            .child(self.render_dim_switch(palette, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::parse_diff;

    #[test]
    fn provided_label_replaces_default_title() {
        let files = parse_diff(
            "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1 @@\n-old\n+new\n",
        );
        let steps = [ReviewStep {
            step: "core".into(),
            group: None,
            why: None,
            label: Some("Cœur".into()),
            files: vec!["src/a.rs".into()],
        }];
        let sections = build_guided_sections(&files, &steps);
        assert_eq!(sections.len(), 1);
        assert_eq!(sections[0].label.as_ref(), "1 · CŒUR");
    }
}
