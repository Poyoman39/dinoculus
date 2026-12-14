use std::collections::HashMap;
use std::ops::Range;
use std::time::Instant;

use gpui::{
    Context, Corner, Div, FontWeight, IntoElement, Stateful, anchored, deferred, div, point,
    prelude::*, px, rgb, rgba,
};
use gpui_component::{Icon, IconName, Sizable};
use serde::Deserialize;

use crate::command::run_shell;
use crate::diff::{FileDiff, Hunk, LineKind, find_file_index};
use crate::review::title_strip::render_pill;
use crate::review::{ReviewView, get_hunk_key};
use crate::settings::get_settings;
use crate::spinner::{SpinnerSize, render_spinner};
use crate::theme::Palette;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Attention {
    pub path: String,
    pub hunk: usize,
    pub score: f32,
}

#[derive(Deserialize)]
struct AttentionOutput {
    attention: Vec<Attention>,
}

const PROMPT: &str = "You help a human review a code diff. Score each hunk below from 0 to 1 by how much of a human reviewer's attention it deserves: 1 = risky or subtle, read it carefully; 0 = trivial or mechanical.
Reply with raw JSON only: no markdown code fence, no prose, nothing else, in exactly this format:
{\"attention\":[{\"path\":\"src/a.rs\",\"hunk\":0,\"score\":0.8}]}
`path` and `hunk` identify a hunk as given below; `hunk` is its 0-based index within its file.
";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AttentionLevel {
    Medium,
    High,
}

impl AttentionLevel {
    fn from_score(score: f32) -> Option<Self> {
        if score >= 0.7 {
            Some(Self::High)
        } else if score >= 0.4 {
            Some(Self::Medium)
        } else {
            None
        }
    }

    fn get_opacity(self) -> f32 {
        match self {
            Self::Medium => 0.2,
            Self::High => 0.5,
        }
    }

    pub fn get_label(self) -> &'static str {
        match self {
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn count_filled_segments(self) -> usize {
        match self {
            Self::Medium => 2,
            Self::High => 3,
        }
    }

    pub fn to_rgba(self, color: u32) -> u32 {
        color << 8 | (self.get_opacity() * 255.).round() as u32
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HunkScore {
    pub level: AttentionLevel,
    pub score: f32,
}

impl HunkScore {
    pub fn get_percent(self) -> u32 {
        (self.score * 100.).round() as u32
    }
}

pub fn build_attention_scores(
    files: &[FileDiff],
    attention: &[Attention],
) -> HashMap<(usize, usize), HunkScore> {
    attention
        .iter()
        .filter_map(|item| {
            let file = find_file_index(files, &item.path)
                .filter(|&file| item.hunk < files[file].hunks.len())?;
            let score = item.score.clamp(0., 1.);
            AttentionLevel::from_score(score)
                .map(|level| ((file, item.hunk), HunkScore { level, score }))
        })
        .collect()
}

pub fn run_attention(command: &str, files: &[FileDiff]) -> Result<Vec<Attention>, String> {
    run_shell(command, Some(&build_attention_prompt(files)), None)
        .and_then(|output| parse_attention_output(&output))
}

fn parse_attention_output(output: &str) -> Result<Vec<Attention>, String> {
    let trimmed = output.trim();
    let parse = |text: &str| serde_json::from_str::<AttentionOutput>(text.trim());
    parse(trimmed)
        .or_else(|error| {
            [extract_fenced_block(trimmed), extract_braced_span(trimmed)]
                .into_iter()
                .flatten()
                .find_map(|candidate| parse(candidate).ok())
                .ok_or(error)
        })
        .map(|parsed| parsed.attention)
        .map_err(|error| format!("unexpected attention output: {error}"))
}

fn extract_fenced_block(text: &str) -> Option<&str> {
    let opening = text.find("```")?;
    let after_opening = &text[opening + 3..];
    let body = &after_opening[after_opening.find('\n')? + 1..];
    body.find("```").map(|closing| &body[..closing])
}

fn extract_braced_span(text: &str) -> Option<&str> {
    let start = text.find('{')?;
    let end = text.rfind('}')?;
    (start < end).then(|| &text[start..=end])
}

fn build_attention_prompt(files: &[FileDiff]) -> String {
    let hunks: String = files
        .iter()
        .flat_map(|file| {
            file.hunks
                .iter()
                .enumerate()
                .map(move |(index, hunk)| format_hunk(&file.path, index, hunk))
        })
        .collect();
    format!("{PROMPT}{hunks}")
}

fn format_hunk(path: &str, index: usize, hunk: &Hunk) -> String {
    let lines: String = hunk
        .lines
        .iter()
        .map(|line| {
            let sign = match line.kind {
                LineKind::Added => '+',
                LineKind::Removed => '-',
                LineKind::Context => ' ',
            };
            format!("{sign}{}\n", line.text)
        })
        .collect();
    format!("\npath: {path}\nhunk: {index}\n{}\n{lines}", hunk.header)
}

pub const ATTENTION_BAR_WIDTH: f32 = 4.;
const ATTENTION_SEGMENTS: usize = 3;
const ATTENTION_HINT: &str = "Hunks scored for review attention. Grey band: stronger = look closer. It highlights only; you judge.";

impl ReviewView {
    pub fn build_attention_marks(&self, palette: &Palette) -> Vec<(Range<f32>, u32)> {
        if self.attention_scores.is_empty() {
            return Vec::new();
        }
        let total = self.rows.len().max(1) as f32;
        let scored: Vec<(usize, (usize, usize), AttentionLevel)> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let key = get_hunk_key(*row)?;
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

    pub fn start_attention(&mut self, cx: &mut Context<Self>) {
        if self.review.folder || self.attention_started.is_some() {
            return;
        }
        let Some(command) = get_settings().attention_command.clone() else {
            return;
        };
        self.attention_started = Some(Instant::now());
        self.error = None;
        let files = self.review.files.clone();
        let diff_name = self.get_active_name().map(str::to_string);
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { run_attention(&command, &files) })
                .await;
            view.update(cx, |view, cx| view.finish_attention(diff_name, result, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn finish_attention(
        &mut self,
        diff_name: Option<String>,
        result: Result<Vec<Attention>, String>,
        cx: &mut Context<Self>,
    ) {
        self.attention_started = None;
        match result {
            Ok(_) if self.get_active_name() != diff_name.as_deref() => {}
            Ok(attention) => {
                self.attention_scores = build_attention_scores(&self.review.files, &attention);
                self.attention_hovered = None;
            }
            Err(error) => self.error = Some(error.into()),
        }
        cx.notify();
    }

    pub fn hover_attention(&mut self, row: usize, hovered: bool, cx: &mut Context<Self>) {
        let next = if hovered {
            Some(row)
        } else if self.attention_hovered == Some(row) {
            None
        } else {
            self.attention_hovered
        };
        if next != self.attention_hovered {
            self.attention_hovered = next;
            cx.notify();
        }
    }

    pub fn render_attention_pill(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let running = self.attention_started.is_some();
        let done = !running && !self.attention_scores.is_empty();
        let label = match (running, done) {
            (true, _) => "Analyzing…",
            (false, true) => "Attention map",
            (false, false) => "Analyze attention",
        };
        render_pill(palette)
            .id("attention")
            .flex()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(palette.accent)))
            .on_click(cx.listener(|view, _, _, cx| view.start_attention(cx)))
            .when(done, |pill| pill.child(Icon::new(IconName::Check).size_3p5()))
            .child(label)
            .when_some(self.attention_started, |pill, started| {
                pill.child(render_spinner("attention-spinner", SpinnerSize::Small))
                    .child(
                        div()
                            .text_color(rgb(palette.text_muted))
                            .child(format!("{} s", started.elapsed().as_secs())),
                    )
            })
    }

    pub fn render_attention_bar(
        &self,
        row: usize,
        file: usize,
        hunk: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let key = (file, hunk);
        self.attention_scores.get(&key).map(|&scored| {
            let hovered = self
                .attention_hovered
                .and_then(|hovered_row| self.rows.get(hovered_row).copied())
                .and_then(get_hunk_key)
                == Some(key);
            div()
                .id(("attention-band", row))
                .absolute()
                .left_0()
                .top_0()
                .h_full()
                .w(px(ATTENTION_BAR_WIDTH))
                .bg(if hovered {
                    rgb(palette.text_muted)
                } else {
                    rgba(scored.level.to_rgba(palette.text_muted))
                })
                .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                    view.hover_attention(row, *hovered, cx)
                }))
                .when(self.attention_hovered == Some(row), |band| {
                    band.child(render_attention_tooltip(scored, palette))
                })
        })
    }
}

fn render_attention_tooltip(scored: HunkScore, palette: &Palette) -> impl IntoElement {
    let filled = scored.level.count_filled_segments();
    deferred(
        anchored()
            .anchor(Corner::TopLeft)
            .offset(point(px(ATTENTION_BAR_WIDTH + 8.), px(0.)))
            .snap_to_window_with_margin(px(8.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .px_2()
                    .py_1p5()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.card))
                    .shadow_md()
                    .text_size(px(12.))
                    .text_color(rgb(palette.text))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                        "Attention: {} · {}%",
                        scored.level.get_label(),
                        scored.get_percent()
                    )))
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .children((0..ATTENTION_SEGMENTS).map(|segment| {
                                div().w(px(16.)).h(px(4.)).rounded_full().bg(rgb(
                                    if segment < filled {
                                        palette.text_muted
                                    } else {
                                        palette.border
                                    },
                                ))
                            })),
                    )
                    .child(
                        div()
                            .w(px(240.))
                            .text_color(rgb(palette.text_muted))
                            .child(ATTENTION_HINT),
                    ),
            ),
    )
    .with_priority(1)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn build_expected() -> Vec<Attention> {
        vec![Attention {
            path: "src/a.rs".to_string(),
            hunk: 0,
            score: 0.8,
        }]
    }

    #[test]
    fn parses_fenced_json_with_tag_and_prose() {
        let output = "Here you go:\n```json\n{\"attention\":[{\"path\":\"src/a.rs\",\"hunk\":0,\"score\":0.8}]}\n```\nDone.";
        assert_eq!(parse_attention_output(output), Ok(build_expected()));
    }

    #[test]
    fn parses_fenced_json_without_tag() {
        let output = "```\n{\"attention\":[{\"path\":\"src/a.rs\",\"hunk\":0,\"score\":0.8}]}\n```";
        assert_eq!(parse_attention_output(output), Ok(build_expected()));
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_attention_output("no json here").is_err());
    }
}
