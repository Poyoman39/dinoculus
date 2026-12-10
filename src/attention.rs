use std::collections::HashMap;

use serde::Deserialize;

use crate::command::run_shell;
use crate::diff::{FileDiff, Hunk, LineKind};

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
Reply with JSON only, nothing else, in exactly this format:
{\"attention\":[{\"path\":\"src/a.rs\",\"hunk\":0,\"score\":0.8}]}
`path` and `hunk` identify a hunk as given below; `hunk` is its 0-based index within its file.
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
            let file = files
                .iter()
                .position(|file| file.path.as_ref() == item.path)
                .filter(|&file| item.hunk < files[file].hunks.len())?;
            let score = item.score.clamp(0., 1.);
            AttentionLevel::from_score(score)
                .map(|level| ((file, item.hunk), HunkScore { level, score }))
        })
        .collect()
}

pub fn run_attention(command: &str, files: &[FileDiff]) -> Result<Vec<Attention>, String> {
    run_shell(command, Some(&build_attention_prompt(files)), None).and_then(|output| {
        serde_json::from_str::<AttentionOutput>(output.trim())
            .map(|parsed| parsed.attention)
            .map_err(|error| format!("unexpected attention output: {error}"))
    })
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
