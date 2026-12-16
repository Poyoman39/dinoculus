use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::time::Instant;

use gpui::{
    AnyElement, Context, Corner, Div, FontWeight, IntoElement, SharedString, Stateful, anchored,
    deferred, div, pattern_slash, point, prelude::*, px, rgb, rgba,
};
use gpui_component::{Icon, IconName};
use serde::Deserialize;

use crate::command::run_shell;
use crate::diff::{FileDiff, Hunk, LineKind, LineRef, Side, find_file_index, find_line};
use crate::review::guided::{GuidedSection, build_guided_sections};
use crate::review::title_strip::render_pill;
use crate::review::{ReviewView, Row, get_hunk_key};
use crate::settings::get_settings;
use crate::spinner::{SpinnerSize, render_spinner};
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
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ReviewStep {
    pub step: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub why: Option<String>,
    #[serde(default)]
    pub files: Vec<String>,
}

#[derive(Default)]
pub struct AttentionScores {
    pub hunks: HashMap<(usize, usize), HunkScore>,
    pub lines: BTreeMap<LineRef, SharedString>,
    pub sections: Vec<GuidedSection>,
    pub analyzed: bool,
}

impl AttentionScores {
    pub fn is_empty(&self) -> bool {
        self.hunks.is_empty() && self.lines.is_empty()
    }
}

#[derive(Deserialize)]
pub struct AttentionOutput {
    attention: Vec<Attention>,
    #[serde(default)]
    steps: Vec<ReviewStep>,
}

const MEDIUM_SCORE: f32 = 0.4;

const PROMPT: &str = "You help a human review a code diff. Score each hunk below from 0 to 1 by how much of a human reviewer's attention it deserves: 1 = risky or subtle, read it carefully; 0 = trivial or mechanical.
Reply with raw JSON only: no markdown code fence, no prose, nothing else, in exactly this format:
{\"attention\":[{\"path\":\"src/a.rs\",\"hunk\":0,\"score\":0.8,\"lines\":[{\"line\":12,\"side\":\"RIGHT\",\"reason\":\"Leaked secret\"}]}],\"steps\":[{\"step\":\"core\",\"group\":\"Parser\",\"why\":\"The parser now accepts tabs.\",\"files\":[\"src/a.rs\"]}]}
`path` and `hunk` identify a hunk as given below; `hunk` is its 0-based index within its file. Each hunk line starts with its line number: the old one for a removed line, the new one otherwise.
Add `lines` only for a line that must not ship as is (leaked secret, debug output left in, destructive change, obvious bug): `line` is its number, `side` is \"LEFT\" for a removed line and \"RIGHT\" otherwise, `reason` is 2 to 5 words. Omit `lines` otherwise.
Also sort every file of the diff into `steps`, so a reviewer reads related files together. `step` is one of: contract (types, interfaces, schemas, public signatures), usage (callers adapting to a changed API), core (the actual logic change), data (migrations, stored formats), removed (deleted files, dead code), mechanical (renames, moves, imports, formatting), tests, docs (docs, CI, dependencies, config), generated (lockfiles, snapshots, generated code). List each file in exactly one entry. Add `group` (1 to 3 words) only when it helps split a step into 2 to 4 parts; those entries share the same `step`. `why` is one short sentence telling the reviewer what the entry changes.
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
                        .map(|anchor| (anchor, SharedString::from(flagged.reason.clone())))
                })
            })
            .collect(),
        sections: build_guided_sections(files, steps),
        analyzed: !attention.is_empty() || !steps.is_empty(),
    }
}

pub fn run_attention(command: &str, files: &[FileDiff]) -> Result<AttentionOutput, String> {
    run_shell(command, Some(&build_attention_prompt(files)), None)
        .and_then(|output| parse_attention_output(&output))
}

fn parse_attention_output(output: &str) -> Result<AttentionOutput, String> {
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
    format!(
        "{PROMPT}List only hunks scoring {MEDIUM_SCORE} or more and omit the others; an empty `attention` list is fine. Still list a hunk scoring below {MEDIUM_SCORE} when it has `lines`: flagged lines show whatever the hunk score.\n{hunks}"
    )
}

fn find_analyzed_diff<'a>(
    diffs: impl IntoIterator<Item = (Option<&'a str>, &'a [FileDiff])>,
    diff_name: Option<&str>,
    files: &[FileDiff],
) -> Option<usize> {
    diffs
        .into_iter()
        .enumerate()
        .find(|(_, (name, _))| *name == diff_name)
        .filter(|(_, (_, diff_files))| *diff_files == files)
        .map(|(index, _)| index)
}

fn format_hunk(path: &str, index: usize, hunk: &Hunk) -> String {
    let lines: String = hunk
        .lines
        .iter()
        .map(|line| {
            let (sign, number) = match line.kind {
                LineKind::Added => ('+', line.new),
                LineKind::Removed => ('-', line.old),
                LineKind::Context => (' ', line.new),
            };
            format!("{:>4} {sign}{}\n", number.unwrap_or_default(), line.text)
        })
        .collect();
    format!("\npath: {path}\nhunk: {index}\n{}\n{lines}", hunk.header)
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

    pub fn start_attention(&mut self, cx: &mut Context<Self>) {
        if self.review.folder || self.attention_started.is_some() {
            return;
        }
        let Some(command) = get_settings().get_attention_command().map(str::to_string) else {
            return;
        };
        self.attention_started = Some(Instant::now());
        self.error = None;
        let files = self.review.files.clone();
        let run_files = files.clone();
        let diff_name = self.get_active_name().map(str::to_string);
        self.attention_diff_name = diff_name.clone();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { run_attention(&command, &run_files) })
                .await;
            view.update(cx, |view, cx| {
                view.finish_attention(diff_name, &files, result, cx)
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn finish_attention(
        &mut self,
        diff_name: Option<String>,
        files: &[FileDiff],
        result: Result<AttentionOutput, String>,
        cx: &mut Context<Self>,
    ) {
        self.attention_started = None;
        match result {
            Ok(AttentionOutput { attention, steps }) => {
                let target = find_analyzed_diff(
                    self.list_diffs().map(|parts| (parts.name, parts.files)),
                    diff_name.as_deref(),
                    files,
                );
                let scores = AttentionScores {
                    analyzed: true,
                    ..build_attention_scores(files, &attention, &steps)
                };
                if let Some(index) = target {
                    self.store_attention_scores(index, scores, cx);
                }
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

    pub fn render_attention_pill(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let running = self.attention_started.is_some();
        let done = !running && !self.attention_scores.is_empty();
        #[cfg(not(target_os = "macos"))]
        if done {
            return self.render_attention_menu_button(cx);
        }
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
            .on_click(cx.listener(|view, _, window, cx| view.click_attention_pill(window, cx)))
            .when(done, |pill| {
                pill.child(Icon::new(IconName::Check).size_3p5())
            })
            .child(label)
            .when_some(self.attention_started, |pill, started| {
                pill.child(render_spinner("attention-spinner", SpinnerSize::Small))
                    .child(
                        div()
                            .text_color(rgb(palette.text_muted))
                            .child(format!("{} s", started.elapsed().as_secs())),
                    )
            })
            .into_any_element()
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

pub fn render_flag_reason(reason: &SharedString, palette: &Palette) -> Div {
    div()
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
            lines: Vec::new(),
        }]
    }

    #[test]
    fn parses_flagged_lines() {
        let output = "{\"attention\":[{\"path\":\"src/a.rs\",\"hunk\":0,\"score\":0.8,\"lines\":[{\"line\":12,\"side\":\"LEFT\",\"reason\":\"Destructive change\"}]}]}";
        let parsed = parse_attention_output(output).map(|parsed| parsed.attention[0].lines.clone());
        assert_eq!(
            parsed,
            Ok(vec![FlaggedLine {
                line: 12,
                side: Side::Left,
                reason: "Destructive change".to_string(),
            }])
        );
    }

    #[test]
    fn parses_fenced_json_with_tag_and_prose() {
        let output = "Here you go:\n```json\n{\"attention\":[{\"path\":\"src/a.rs\",\"hunk\":0,\"score\":0.8}]}\n```\nDone.";
        assert_eq!(
            parse_attention_output(output).map(|parsed| parsed.attention),
            Ok(build_expected())
        );
    }

    #[test]
    fn parses_fenced_json_without_tag() {
        let output = "```\n{\"attention\":[{\"path\":\"src/a.rs\",\"hunk\":0,\"score\":0.8}]}\n```";
        assert_eq!(
            parse_attention_output(output).map(|parsed| parsed.attention),
            Ok(build_expected())
        );
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse_attention_output("no json here").is_err());
    }

    fn build_files(path: &'static str, added: usize) -> Vec<FileDiff> {
        vec![FileDiff {
            path: SharedString::from(path),
            status: crate::diff::FileStatus::Modified,
            added,
            removed: 0,
            binary: false,
            hunks: Vec::new(),
        }]
    }

    #[test]
    fn finds_parked_diff_after_switch() {
        let first = build_files("src/a.rs", 1);
        let second = build_files("src/b.rs", 1);
        let diffs = [(Some("first"), &first[..]), (Some("second"), &second[..])];
        assert_eq!(find_analyzed_diff(diffs, Some("first"), &first), Some(0));
    }

    #[test]
    fn drops_run_when_diff_files_changed() {
        let before = build_files("src/a.rs", 1);
        let after = build_files("src/a.rs", 2);
        let diffs = [(Some("first"), &after[..])];
        assert_eq!(find_analyzed_diff(diffs, Some("first"), &before), None);
    }

    #[test]
    fn drops_run_when_diff_is_gone() {
        let files = build_files("src/a.rs", 1);
        let diffs = [(Some("first"), &files[..])];
        assert_eq!(find_analyzed_diff(diffs, Some("second"), &files), None);
    }
}
