use std::ops::Range;

use gpui::SharedString;
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LineKind {
    Added,
    Removed,
    Context,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, PartialEq, Hash)]
pub struct DiffLine {
    pub kind: LineKind,
    pub old: Option<u32>,
    pub new: Option<u32>,
    pub text: SharedString,
    pub raw: Option<SharedString>,
    pub changes: Vec<Range<usize>>,
}

const TAB: &str = "    ";

pub fn build_line(kind: LineKind, old: Option<u32>, new: Option<u32>, content: &str) -> DiffLine {
    DiffLine {
        kind,
        old,
        new,
        text: expand_tabs(content).into(),
        raw: content.contains('\t').then(|| content.to_string().into()),
        changes: Vec::new(),
    }
}

pub fn get_raw_text(line: &DiffLine) -> &str {
    line.raw.as_ref().unwrap_or(&line.text)
}

pub fn get_line_position(line: &DiffLine) -> (Side, Option<u32>) {
    match line.kind {
        LineKind::Removed => (Side::Left, line.old),
        LineKind::Added | LineKind::Context => (Side::Right, line.new),
    }
}

#[derive(Debug, PartialEq, Hash)]
pub struct Hunk {
    pub header: SharedString,
    pub old_range: Range<u32>,
    pub new_range: Range<u32>,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
}

#[derive(Debug, PartialEq, Hash)]
pub struct FileDiff {
    pub path: SharedString,
    pub status: FileStatus,
    pub added: usize,
    pub removed: usize,
    pub binary: bool,
    pub hunks: Vec<Hunk>,
}

#[cfg(test)]
pub fn parse_diff(text: &str) -> Vec<FileDiff> {
    split_diff(text).map(parse_file).collect()
}

pub fn split_diff(text: &str) -> impl Iterator<Item = &str> {
    text.strip_prefix("diff --git ")
        .into_iter()
        .flat_map(|rest| rest.split("\ndiff --git "))
}

pub fn find_gap(hunks: &[Hunk], gap: usize, line_count: u32) -> Range<u32> {
    let end_of_file = line_count.saturating_add(1);
    let start = gap
        .checked_sub(1)
        .and_then(|previous| hunks.get(previous))
        .map_or(1, |hunk| hunk.new_range.end)
        .min(end_of_file);
    let end = hunks
        .get(gap)
        .map_or(end_of_file, |hunk| hunk.new_range.start)
        .clamp(start, end_of_file);
    start..end
}

pub fn find_old_line(hunks: &[Hunk], gap: usize, line: u32) -> Option<u32> {
    match hunks.get(gap) {
        Some(next) => next
            .old_range
            .start
            .checked_sub(next.new_range.start.checked_sub(line)?),
        None => {
            let last = hunks.last()?;
            line.checked_sub(last.new_range.end)
                .map(|distance| last.old_range.end + distance)
        }
    }
}

pub fn expand_tabs(text: &str) -> String {
    text.replace('\t', TAB)
}

pub fn expand_offset(text: &str, offset: usize) -> usize {
    offset + (TAB.len() - 1) * text[..offset].matches('\t').count()
}

pub fn parse_file(chunk: &str) -> FileDiff {
    let (header, hunks) = chunk
        .split_once("\n@@ ")
        .map(|(header, body)| (header, body.split("\n@@ ").map(parse_hunk).collect()))
        .unwrap_or((chunk, Vec::new()));
    let count_kind = |kind: LineKind| -> usize {
        hunks
            .iter()
            .map(|hunk: &Hunk| hunk.lines.iter().filter(|line| line.kind == kind).count())
            .sum()
    };
    FileDiff {
        path: parse_path(header).to_string().into(),
        status: parse_status(header),
        added: count_kind(LineKind::Added),
        removed: count_kind(LineKind::Removed),
        binary: header.lines().any(|line| line.starts_with("Binary files ")),
        hunks,
    }
}

fn parse_status(header: &str) -> FileStatus {
    header
        .lines()
        .find_map(|line| {
            if line.starts_with("new file mode") {
                Some(FileStatus::Added)
            } else if line.starts_with("deleted file mode") {
                Some(FileStatus::Deleted)
            } else {
                None
            }
        })
        .unwrap_or(FileStatus::Modified)
}

fn parse_path(header: &str) -> &str {
    let field_of = |prefix: &str| {
        header
            .lines()
            .find_map(|line| line.strip_prefix(prefix))
            .map(|path| path.trim_end_matches('\t'))
    };
    field_of("+++ b/")
        .or_else(|| field_of("rename to "))
        .or_else(|| field_of("--- a/"))
        .or_else(|| {
            header
                .lines()
                .next()
                .and_then(|first| first.rsplit_once(" b/"))
                .map(|(_, path)| path)
        })
        .unwrap_or(header)
}

fn parse_hunk(text: &str) -> Hunk {
    let (range_line, body) = text.split_once('\n').unwrap_or((text, ""));
    let (old_range, new_range) = parse_ranges(range_line);
    let lines: Vec<DiffLine> = body
        .lines()
        .filter_map(classify_line)
        .scan(
            (old_range.start, new_range.start),
            |(old, new), (kind, content)| {
                let line = build_line(
                    kind,
                    (kind != LineKind::Added).then_some(*old),
                    (kind != LineKind::Removed).then_some(*new),
                    content,
                );
                *old += u32::from(kind != LineKind::Added);
                *new += u32::from(kind != LineKind::Removed);
                Some(line)
            },
        )
        .collect();
    let changes: Vec<Vec<Range<usize>>> = (0..lines.len())
        .map(|index| {
            find_partner(&lines, index)
                .map(|partner| find_changes(&lines[index], &lines[partner]))
                .unwrap_or_default()
        })
        .collect();
    Hunk {
        header: format!("@@ {range_line}").into(),
        old_range,
        new_range,
        lines: lines
            .into_iter()
            .zip(changes)
            .map(|(line, changes)| DiffLine { changes, ..line })
            .collect(),
    }
}

fn count_run(kinds: impl Iterator<Item = LineKind>, kind: LineKind) -> usize {
    kinds.take_while(|each| *each == kind).count()
}

fn find_partner(lines: &[DiffLine], index: usize) -> Option<usize> {
    let kinds = |range: Range<usize>| lines[range].iter().map(|line| line.kind);
    match lines[index].kind {
        LineKind::Removed => {
            let offset = count_run(kinds(0..index).rev(), LineKind::Removed);
            let end = index + count_run(kinds(index..lines.len()), LineKind::Removed);
            let added = count_run(kinds(end..lines.len()), LineKind::Added);
            (offset < added).then_some(end + offset)
        }
        LineKind::Added => {
            let offset = count_run(kinds(0..index).rev(), LineKind::Added);
            let start = index - offset;
            let removed = count_run(kinds(0..start).rev(), LineKind::Removed);
            (offset < removed).then_some(start - removed + offset)
        }
        LineKind::Context => None,
    }
}

fn find_changes(line: &DiffLine, partner: &DiffLine) -> Vec<Range<usize>> {
    let (old, new, side) = match line.kind {
        LineKind::Removed => (line, partner, Side::Left),
        _ => (partner, line, Side::Right),
    };
    find_word_changes(&old.text, &new.text, side)
}

pub fn find_word_changes(old: &str, new: &str, side: Side) -> Vec<Range<usize>> {
    let (own, other) = match side {
        Side::Left => (ChangeTag::Delete, ChangeTag::Insert),
        Side::Right => (ChangeTag::Insert, ChangeTag::Delete),
    };
    let diff = TextDiff::configure().diff_unicode_words(old, new);
    diff.iter_all_changes()
        .filter(|change| change.tag() != other)
        .scan(0, |position, change| {
            let start = *position;
            *position += change.value().len();
            Some((change.tag(), start..*position))
        })
        .filter(|(tag, _)| *tag == own)
        .map(|(_, range)| range)
        .collect()
}

fn classify_line(line: &str) -> Option<(LineKind, &str)> {
    let kind = match line.as_bytes().first()? {
        b'+' => LineKind::Added,
        b'-' => LineKind::Removed,
        b' ' => LineKind::Context,
        _ => return None,
    };
    Some((kind, &line[1..]))
}

fn parse_ranges(range_line: &str) -> (Range<u32>, Range<u32>) {
    let (old_field, rest) = range_line.split_once(' ').unwrap_or((range_line, ""));
    let new_field = rest.split(' ').next().unwrap_or("");
    (parse_range(old_field, '-'), parse_range(new_field, '+'))
}

fn parse_range(field: &str, sign: char) -> Range<u32> {
    let (start, count) = field
        .strip_prefix(sign)
        .map(|range| range.split_once(',').unwrap_or((range, "1")))
        .map_or((0, 0), |(start, count)| {
            (start.parse().unwrap_or(0), count.parse().unwrap_or(0))
        });
    let first = start + u32::from(count == 0);
    first..first + count
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LineRef {
    pub file: usize,
    pub hunk: usize,
    pub line: usize,
}
pub fn find_file<'a>(files: &'a [FileDiff], path: &SharedString) -> Option<&'a FileDiff> {
    files.iter().find(|file| file.path == *path)
}
pub fn find_line(files: &[FileDiff], file: usize, side: Side, target: u32) -> Option<LineRef> {
    files[file]
        .hunks
        .iter()
        .enumerate()
        .find_map(|(hunk, diff)| {
            diff.lines
                .iter()
                .position(|line| match side {
                    Side::Right => line.kind != LineKind::Removed && line.new == Some(target),
                    Side::Left => line.kind != LineKind::Added && line.old == Some(target),
                })
                .map(|line| LineRef { file, hunk, line })
        })
}

pub fn find_file_index(files: &[FileDiff], path: &str) -> Option<usize> {
    files.iter().position(|file| file.path.as_ref() == path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: LineKind, old: Option<u32>, new: Option<u32>, text: &str) -> DiffLine {
        DiffLine {
            kind,
            old,
            new,
            text: text.to_string().into(),
            raw: None,
            changes: Vec::new(),
        }
    }

    #[test]
    fn parses_modified_file_with_two_hunks() {
        let text = "diff --git a/src/lib.rs b/src/lib.rs\n\
index 1111111..2222222 100644\n\
--- a/src/lib.rs\n\
+++ b/src/lib.rs\n\
@@ -1,3 +1,3 @@ fn main()\n \
first\n\
-old\n\
+new\n \
third\n\
@@ -10,2 +10,3 @@\n \
ten\n\
+\tadded\n \
eleven\n";
        let files = parse_diff(text);
        assert_eq!(files.len(), 1);
        let file = &files[0];
        assert_eq!(file.path.as_ref(), "src/lib.rs");
        assert_eq!((file.added, file.removed), (2, 1));
        assert_eq!(file.hunks[0].header.as_ref(), "@@ -1,3 +1,3 @@ fn main()");
        assert_eq!(
            file.hunks[0].lines,
            vec![
                line(LineKind::Context, Some(1), Some(1), "first"),
                DiffLine {
                    changes: vec![std::ops::Range { start: 0, end: 3 }],
                    ..line(LineKind::Removed, Some(2), None, "old")
                },
                DiffLine {
                    changes: vec![std::ops::Range { start: 0, end: 3 }],
                    ..line(LineKind::Added, None, Some(2), "new")
                },
                line(LineKind::Context, Some(3), Some(3), "third"),
            ]
        );
        assert_eq!(
            file.hunks[1].lines,
            vec![
                line(LineKind::Context, Some(10), Some(10), "ten"),
                DiffLine {
                    raw: Some("\tadded".into()),
                    ..line(LineKind::Added, None, Some(11), "    added")
                },
                line(LineKind::Context, Some(11), Some(12), "eleven"),
            ]
        );
    }

    #[test]
    fn marks_changed_words_in_paired_lines() {
        let hunk = parse_hunk("-1 +1 @@\n-let a = 1;\n-gone\n+let b = 1;\n");
        let changes: Vec<_> = hunk.lines.iter().map(|line| line.changes.clone()).collect();
        assert_eq!(changes, vec![vec![4..5], Vec::new(), vec![4..5]]);
    }

    #[test]
    fn parses_new_deleted_renamed_and_binary_files() {
        let text = "diff --git a/new.txt b/new.txt\n\
new file mode 100644\n\
--- /dev/null\n\
+++ b/new.txt\n\
@@ -0,0 +1,2 @@\n\
+one\n\
+two\n\
\\ No newline at end of file\n\
diff --git a/gone.txt b/gone.txt\n\
deleted file mode 100644\n\
--- a/gone.txt\n\
+++ /dev/null\n\
@@ -1 +0,0 @@\n\
-bye\n\
diff --git a/old name.rs b/new name.rs\n\
similarity index 100%\n\
rename from old name.rs\n\
rename to new name.rs\n\
diff --git a/logo.png b/logo.png\n\
Binary files a/logo.png and b/logo.png differ\n";
        let files = parse_diff(text);
        let summary: Vec<(&str, FileStatus, usize, usize, bool, usize)> = files
            .iter()
            .map(|file| {
                (
                    file.path.as_ref(),
                    file.status,
                    file.added,
                    file.removed,
                    file.binary,
                    file.hunks.len(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                ("new.txt", FileStatus::Added, 2, 0, false, 1),
                ("gone.txt", FileStatus::Deleted, 0, 1, false, 1),
                ("new name.rs", FileStatus::Modified, 0, 0, false, 0),
                ("logo.png", FileStatus::Modified, 0, 0, true, 0),
            ]
        );
        assert_eq!(
            files[0].hunks[0].lines[1],
            line(LineKind::Added, None, Some(2), "two")
        );
        assert_eq!(
            files[1].hunks[0].lines,
            vec![line(LineKind::Removed, Some(1), None, "bye")]
        );
    }

    #[test]
    fn finds_gaps_around_hunks_and_pure_deletions() {
        let text = "diff --git a/a.txt b/a.txt\n--- a/a.txt\n+++ b/a.txt\n@@ -3,2 +3,3 @@\n c\n-d\n+x\n+y\n@@ -10,2 +10,0 @@\n-j\n-k\n";
        let hunks = &parse_diff(text)[0].hunks;
        assert_eq!(
            [0, 1, 2].map(|gap| find_gap(hunks, gap, 12)),
            [1..3, 6..11, 11..13]
        );
        assert_eq!(
            [0, 1, 2].map(|gap| find_gap(hunks, gap, 4)),
            [1..3, 5..5, 5..5]
        );
        assert_eq!(
            [(0, 2), (1, 6), (2, 11)].map(|(gap, line)| find_old_line(hunks, gap, line)),
            [Some(2), Some(5), Some(12)]
        );
    }

    #[test]
    fn parses_empty_diff() {
        assert!(parse_diff("").is_empty());
    }
}
