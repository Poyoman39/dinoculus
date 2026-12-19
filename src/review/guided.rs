use std::cmp::Ordering;
use std::collections::HashSet;
use std::iter::once;
use std::sync::Arc;

use cpui::{CursorIcon, Response, Ui};

use crate::attention::ReviewStep;
use crate::button::ButtonSize;
use crate::diff::{FileDiff, find_file_index};
use crate::review::rows::{show_collapse_chevron, show_viewed_button};
use crate::review::{ReviewView, Row, RowScroll, dim, tree_card};
use crate::scrollbar::SCROLLBAR_GUTTER;
use crate::theme::{self, rgb};

pub struct GuidedSection {
    label: Arc<str>,
    why: Option<Arc<str>>,
    files: Vec<usize>,
}

#[derive(Default)]
pub(super) struct GuidedUi {
    pub(super) reveal_section: Option<usize>,
}

#[derive(Clone, Copy)]
pub(super) struct PinnedStep {
    pub(super) file: usize,
    pub(super) height: f32,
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
const HOVERED: &str = "hovered";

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
                    why: entry.why.map(Arc::from),
                    files: entry.files.clone(),
                })
        })
        .collect()
}

fn get_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

const PANEL_HEADER_SIZE: f32 = 9.;
const DIFF_HEADER_SIZE: f32 = 11.;
const GROUP_ROW_INSET: f32 = 4.;
pub(super) const BUTTON_INSET: f32 = 5.;
const GROUP_CHEVRON_BOX: f32 = 16.;
const COMPACT_BUTTON_HEIGHT: f32 = 18.;
const STEP_WHY_HEIGHT: f32 = 18.;

impl ReviewView {
    pub(super) fn follow_guided_top_file(&mut self) {
        let top = self.get_top_file();
        if !self.is_guided() || top == self.guided_followed_file {
            return;
        }
        self.guided_followed_file = top;
        if let Some(section) = top.and_then(|file| self.find_file_section(file)) {
            self.guided_ui.reveal_section = Some(section);
        }
    }

    pub(super) fn open_reached_next_step(&mut self) {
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
        if self.is_row_in_reach(end_row) && self.is_row_visible(end_row) {
            self.guided_open_sections.insert(next);
            self.sync_rows();
        }
    }

    fn get_section_why(&self, section: usize) -> Option<Arc<str>> {
        self.attention_scores.sections[section].why.clone()
    }

    fn get_step_height(&self, section: usize) -> f32 {
        let why_height = self.attention_scores.sections[section]
            .why
            .as_ref()
            .map_or(0., |_| STEP_WHY_HEIGHT);
        BUTTON_INSET + COMPACT_BUTTON_HEIGHT + why_height
    }

    pub(super) fn find_pinned_step(&self) -> Option<PinnedStep> {
        let top_row = *self.rows.get(self.diff_scroll.top)?;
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

    fn toggle_section_viewed(&mut self, section: usize) {
        let files = self.build_section_files().swap_remove(section);
        let viewed = !self.is_section_viewed(&files);
        let changed: Vec<usize> = files
            .into_iter()
            .filter(|file| self.viewed_files.contains(&self.review.files[*file].path) != viewed)
            .collect();
        changed
            .into_iter()
            .for_each(|file| self.toggle_file_viewed(file));
    }

    fn is_section_expanded(&self, section: usize) -> bool {
        self.guided_open_sections.contains(&section)
    }

    fn is_section_dimmed(&self, section: usize) -> bool {
        !self.guided_open_sections.is_empty() && !self.is_section_expanded(section)
    }

    fn toggle_section(&mut self, section: usize) {
        if !self.guided_open_sections.remove(&section) {
            return self.activate_section(section);
        }
        self.guided_closed_sections.insert(section);
        self.reveal_section(section);
    }

    fn activate_section(&mut self, section: usize) {
        self.guided_open_sections.insert(section);
        self.reveal_section(section);
    }

    fn reveal_section(&mut self, section: usize) {
        self.apply_file_order();
        if let Some(row) = self.build_section_files()[section]
            .first()
            .and_then(|file| self.find_row(Row::Step(*file)))
        {
            self.request_scroll(RowScroll::Top(row, 0.));
        }
    }

    pub(super) fn expand_file_section(&mut self, file: usize) {
        if let Some(section) = self.find_file_section(file).filter(|_| self.is_guided())
            && self.guided_open_sections.insert(section)
        {
            self.apply_file_order();
        }
    }

    pub(super) fn reveal_guided_file(&mut self, file: usize) {
        self.expand_file_section(file);
        self.reveal_file(file);
    }
}

pub(super) fn set_hover_cursor(ui: &mut Ui<'_>, response: &Response) {
    if response.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
}

fn show_section_header<R>(
    ui: &mut Ui<'_>,
    label: &str,
    chevron: Option<bool>,
    size: f32,
    indent: f32,
    trailing: impl FnOnce(&mut Ui<'_>) -> R,
) -> (R, Response) {
    let palette = theme::get_palette(ui);
    let hovered = ui.local(HOVERED, || false);
    let (title_color, chevron_color) = if hovered {
        (palette.text, palette.text)
    } else {
        (palette.text_muted, palette.text_faint)
    };
    let (result, header) = ui
        .row()
        .w_fill()
        .gap(8)
        .pl(indent)
        .pr(6)
        .text_size(size)
        .line_height(size + 4.)
        .font_semibold()
        .text_color(rgb(title_color))
        .children_with_response(|ui| {
            ui.row().gap(4).children(|ui| {
                if let Some(collapsed) = chevron {
                    ui.row()
                        .size(GROUP_CHEVRON_BOX, GROUP_CHEVRON_BOX)
                        .center()
                        .text_color(rgb(chevron_color))
                        .children(|ui| show_collapse_chevron(ui, collapsed));
                }
                ui.text(label);
            });
            ui.row().w_fill().h(1).bg(rgb(palette.border));
            trailing(ui)
        });
    ui.local_mut(HOVERED, || false, |hovered| *hovered = header.hovered());
    set_hover_cursor(ui, &header);
    (result, header)
}

fn show_guided_file_row(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    file: usize,
    name: &str,
    current: Option<usize>,
) {
    if tree_card::show_file_row(view, ui, name, file, current).clicked() {
        view.reveal_guided_file(file);
    }
}

pub(super) fn show_step_row(view: &mut ReviewView, ui: &mut Ui<'_>, file: usize) {
    let Some(section) = view.find_section_starting_at(file) else {
        return;
    };
    let palette = theme::get_palette(ui);
    let files = view.build_section_files().swap_remove(section);
    let viewed_count = view.count_viewed(&files);
    let all_viewed = viewed_count == files.len();
    let comment_count = view.count_comments(&files);
    let collapsed = !view.is_section_expanded(section);
    let label = view.attention_scores.sections[section].label.clone();
    let why = view.get_section_why(section);
    let viewed_label = format!("{viewed_count}/{} viewed", files.len());
    ui.column()
        .w_fill()
        .pt(BUTTON_INSET)
        .pl(GROUP_ROW_INSET)
        .pr(SCROLLBAR_GUTTER)
        .when(view.is_section_dimmed(section), |step| {
            step.opacity(DIMMED_GROUP_OPACITY)
        })
        .children(|ui| {
            let (viewed_clicked, header) =
                show_section_header(ui, &label, Some(collapsed), DIFF_HEADER_SIZE, 0., |ui| {
                    if comment_count > 0 {
                        ui.text(match comment_count {
                            1 => "1 comment".to_string(),
                            count => format!("{count} comments"),
                        })
                        .text_size(11.)
                        .line_height(COMPACT_BUTTON_HEIGHT)
                        .font_medium();
                    }
                    if collapsed {
                        ui.text(&viewed_label)
                            .text_size(11.)
                            .line_height(COMPACT_BUTTON_HEIGHT)
                            .font_medium()
                            .when(all_viewed, |counter| {
                                counter.text_color(rgb(palette.added_text))
                            });
                        false
                    } else {
                        show_viewed_button(ui, ButtonSize::Compact, all_viewed, &viewed_label)
                            .clicked()
                    }
                });
            if viewed_clicked {
                view.toggle_section_viewed(section);
            } else if header.clicked() {
                view.toggle_section(section);
            }
            if let Some(why) = why {
                let (_, why_line) = ui
                    .row()
                    .w_fill()
                    .pl(GROUP_CHEVRON_BOX + 4.)
                    .children_with_response(|ui| {
                        ui.text(why)
                            .text_size(11.)
                            .line_height(STEP_WHY_HEIGHT)
                            .text_color(rgb(palette.text_faint))
                            .truncate()
                            .w_fill();
                    });
                set_hover_cursor(ui, &why_line);
                if why_line.clicked() {
                    view.toggle_section(section);
                }
            }
            if collapsed {
                ui.column()
                    .w_fill()
                    .pl(GROUP_CHEVRON_BOX)
                    .pb(4)
                    .children(|ui| {
                        for file in &files {
                            let path = view.review.files[*file].path.clone();
                            ui.key(file, |ui| {
                                show_guided_file_row(view, ui, *file, &path, None)
                            });
                        }
                    });
            }
        });
}

fn show_panel_section(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    section: usize,
    files: &[usize],
    current: Option<usize>,
) -> Response {
    let palette = theme::get_palette(ui);
    let label = view.attention_scores.sections[section].label.clone();
    let why = view.get_section_why(section);
    let viewed = view.is_section_viewed(files);
    let counter = format!("{}/{}", view.count_viewed(files), files.len());
    let (_, group) = ui
        .column()
        .w_fill()
        .when(view.is_section_dimmed(section), |group| {
            group
                .opacity(DIMMED_GROUP_OPACITY)
                .hover(|style| style.opacity(1.))
        })
        .children_with_response(|ui| {
            let (_, header) = ui
                .column()
                .w_fill()
                .pt(if section == 0 { 4 } else { 12 })
                .pb(2)
                .children(|ui| {
                    show_section_header(ui, &label, None, PANEL_HEADER_SIZE, 6., |ui| {
                        ui.text(&counter).font_normal().when(viewed, |counter| {
                            counter.text_color(rgb(palette.added_text))
                        });
                    })
                });
            if let Some(why) = why {
                ui.tooltip(&header, why);
            }
            if header.clicked() {
                view.activate_section(section);
            }
            for file in files {
                let path = view.review.files[*file].path.clone();
                ui.key(file, |ui| {
                    show_guided_file_row(view, ui, *file, get_name(&path), current)
                });
            }
        });
    group
}

pub(super) fn show_panel(view: &mut ReviewView, ui: &mut Ui<'_>) {
    let section_files = view.build_section_files();
    let current = view.get_top_file();
    let reveal = view.guided_ui.reveal_section.take();
    ui.column().fill().children(|ui| {
        ui.scroll()
            .w_fill()
            .h_fill()
            .pr(theme::GAP)
            .pb(8)
            .children(|ui| {
                for (section, files) in section_files.iter().enumerate() {
                    let group = ui.key(section, |ui| {
                        show_panel_section(view, ui, section, files, current)
                    });
                    if reveal == Some(section) {
                        ui.scroll_into_view(&group);
                    }
                }
            });
        dim::show_dim_switch(view, ui);
    });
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
