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
        (score >= 0.7)
            .then_some(Self::High)
            .or_else(|| (score >= 0.4).then_some(Self::Medium))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn build_expected() -> Vec<Attention> {
        vec![Attention { path: "src/a.rs".to_string(), hunk: 0, score: 0.8 }]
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
