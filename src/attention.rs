use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::sync::Arc;

use serde::Deserialize;

use crate::diff::{FileDiff, LineRef, Side, find_file_index, find_line};
use crate::review::guided::{GuidedSection, build_guided_sections};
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
    pub lines: BTreeMap<LineRef, (Arc<str>, Option<Arc<str>>)>,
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
                    find_line(files, file, flagged.side, flagged.line).map(|anchor| {
                        (
                            anchor,
                            (
                                Arc::from(flagged.reason.clone()),
                                flagged.detail.clone().map(Arc::from),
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
pub const FLAG_BAND_WIDTH: f32 = 6.;
pub const FLAG_STRIPE: f32 = 2.;
pub const ATTENTION_SEGMENTS: usize = 3;
pub const ATTENTION_HINT: &str = "Hunks scored for review attention. Grey band: stronger = look closer. It highlights only; you judge.";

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

    pub fn hover_attention(&mut self, row: usize, hovered: bool) {
        self.attention_hovered = if hovered {
            Some(row)
        } else if self.attention_hovered == Some(row) {
            None
        } else {
            self.attention_hovered
        };
    }

    pub fn has_flagged_lines(&self, file: usize) -> bool {
        self.attention_scores
            .lines
            .keys()
            .any(|anchor| anchor.file == file)
    }
}
