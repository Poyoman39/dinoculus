use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use gpui::{
    Context, Corner, Div, FontWeight, IntoElement, SharedString, Stateful, anchored, deferred, div,
    pattern_slash, point, prelude::*, px, rgb, rgba,
};
use serde::Deserialize;

use crate::diff::{FileDiff, LineRef, Side, find_file_index, find_line};
use crate::review::guided::{GuidedSection, build_guided_sections, build_why_tooltip};
use crate::review::{ReviewView, Row, get_hunk_key};
use crate::theme::Palette;

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Attention {
    pub path: String,
    pub hunk: usize,
    pub score: f32,
    #[serde(default)]
    pub lines: Vec<FlaggedLine>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct FlaggedLine {
    pub line: u32,
    pub side: Side,
    pub reason: String,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ReviewStep {
    pub step: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
}

#[derive(Default)]
pub struct AttentionScores {
    pub hunks: HashMap<(usize, usize), HunkScore>,
    pub lines: BTreeMap<LineRef, (SharedString, Option<SharedString>)>,
    pub sections: Vec<GuidedSection>,
}

impl AttentionScores {
    pub fn is_empty(&self) -> bool {
        self.hunks.is_empty() && self.lines.is_empty()
    }
}

const MEDIUM_SCORE: f32 = 0.4;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AttentionLevel {
    Medium,
    High,
}

impl AttentionLevel {
    fn from_score(score: f32) -> Option<Self> {
        if score >= 0.7 {
            Some(Self::High)
        } else if score >= MEDIUM_SCORE {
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
    steps: &[ReviewStep],
) -> AttentionScores {
    let located = attention
        .iter()
        .filter_map(|item| find_file_index(files, &item.path).map(|file| (file, item)));
    AttentionScores {
        hunks: located
            .clone()
            .filter(|(file, item)| item.hunk < files[*file].hunks.len())
            .filter_map(|(file, item)| {
                let score = item.score.clamp(0., 1.);
                AttentionLevel::from_score(score)
                    .map(|level| ((file, item.hunk), HunkScore { level, score }))
            })
            .collect(),
        lines: located
            .flat_map(|(file, item)| {
                item.lines.iter().filter_map(move |flagged| {
                    find_line(files, file, flagged.side, flagged.line)
                        .map(|anchor| {
                            (
                                anchor,
                                (
                                    SharedString::from(flagged.reason.clone()),
                                    flagged.detail.clone().map(SharedString::from),
                                ),
                            )
                        })
                })
            })
            .collect(),
        sections: build_guided_sections(files, steps),
    }
}

pub const ATTENTION_BAR_WIDTH: f32 = 4.;
const FLAG_BAND_WIDTH: f32 = 6.;
const FLAG_STRIPE: f32 = 2.;
const ATTENTION_SEGMENTS: usize = 3;
const ATTENTION_HINT: &str = "Hunks scored for review attention. Grey band: stronger = look closer. It highlights only; you judge.";

impl ReviewView {
    pub fn build_attention_marks(&self, palette: &Palette) -> Vec<(Range<f32>, u32)> {
        if self.attention_scores.is_empty() {
            return Vec::new();
        }
        let AttentionScores { hunks, lines, .. } = &self.attention_scores;
        let total = self.rows.len().max(1) as f32;
        let scored: Vec<(usize, (usize, usize), AttentionLevel)> = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let key = get_hunk_key(*row)?;
                hunks.get(&key).map(|scored| (index, key, scored.level))
            })
            .collect();
        let flagged = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| matches!(row, Row::Line(anchor) if lines.contains_key(anchor)))
            .map(|(index, _)| {
                (
                    index as f32 / total..(index + 1) as f32 / total,
                    palette.flag << 8 | 0xff,
                )
            });
        scored
            .chunk_by(|previous, next| previous.1 == next.1)
            .filter_map(|chunk| Some((chunk.first()?, chunk.last()?)))
            .map(|((start, _, level), (end, _, _))| {
                (
                    *start as f32 / total..(*end + 1) as f32 / total,
                    level.to_rgba(palette.text_muted),
                )
            })
            .chain(flagged)
            .collect()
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

    pub fn render_attention_bar(
        &self,
        row: usize,
        file: usize,
        hunk: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let key = (file, hunk);
        self.attention_scores.hunks.get(&key).map(|&scored| {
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

    pub fn has_flagged_lines(&self, file: usize) -> bool {
        self.attention_scores
            .lines
            .keys()
            .any(|anchor| anchor.file == file)
    }
}

pub fn render_flag_band(palette: &Palette) -> Div {
    div()
        .absolute()
        .left_0()
        .top_0()
        .h_full()
        .w(px(FLAG_BAND_WIDTH))
        .bg(pattern_slash(
            rgb(palette.flag).into(),
            FLAG_STRIPE,
            FLAG_STRIPE,
        ))
}

pub fn render_flag_reason(
    row: usize,
    reason: &SharedString,
    detail: Option<&SharedString>,
    palette: &Palette,
) -> Stateful<Div> {
    div()
        .id(("flag-reason", row))
        .absolute()
        .top(px(2.))
        .right_2()
        .h(px(16.))
        .px_1p5()
        .rounded_full()
        .border_1()
        .border_color(rgb(palette.flag))
        .bg(rgb(palette.card))
        .text_color(rgb(palette.flag))
        .text_size(px(11.))
        .line_height(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .invisible()
        .group_hover("line", Styled::visible)
        .child(format!("⚠ {reason}"))
        .when_some(detail.cloned(), |pill, detail| {
            pill.tooltip(build_why_tooltip(detail))
        })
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
