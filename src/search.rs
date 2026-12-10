use std::collections::HashSet;
use std::ops::Range;

use regex::RegexBuilder;

use crate::diff::FileDiff;
use crate::review::LineRef;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchOption {
    CaseSensitive,
    WholeWord,
    Regex,
}

pub struct SearchMatch {
    pub anchor: LineRef,
    pub range: Range<usize>,
}

pub fn find_matches(
    files: &[FileDiff],
    query: &str,
    options: &HashSet<SearchOption>,
) -> Result<Vec<SearchMatch>, regex::Error> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let pattern = if options.contains(&SearchOption::Regex) {
        query.to_string()
    } else {
        regex::escape(query)
    };
    let bounded = if options.contains(&SearchOption::WholeWord) {
        format!(r"\b(?:{pattern})\b")
    } else {
        pattern
    };
    let regex = RegexBuilder::new(&bounded)
        .case_insensitive(!options.contains(&SearchOption::CaseSensitive))
        .build()?;
    let regex = &regex;
    Ok(files
        .iter()
        .enumerate()
        .flat_map(|(file, diff)| {
            diff.hunks
                .iter()
                .enumerate()
                .flat_map(move |(hunk, block)| {
                    block
                        .lines
                        .iter()
                        .enumerate()
                        .flat_map(move |(line, diff_line)| {
                            regex
                                .find_iter(&diff_line.text)
                                .filter(|occurrence| !occurrence.is_empty())
                                .map(move |occurrence| SearchMatch {
                                    anchor: LineRef { file, hunk, line },
                                    range: occurrence.range(),
                                })
                        })
                })
        })
        .collect())
}

pub fn find_line_matches(matches: &[SearchMatch], anchor: LineRef) -> Range<usize> {
    matches.partition_point(|occurrence| occurrence.anchor < anchor)
        ..matches.partition_point(|occurrence| occurrence.anchor <= anchor)
}
