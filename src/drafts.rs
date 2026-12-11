use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::env;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use gpui::{App, Context, SharedString, Window};
use serde::{Deserialize, Serialize};

use crate::badge::build_badge_markdown;
use crate::diff::{
    DiffLine, FileDiff, LineRef, Side, find_file, find_file_index, find_line, get_line_position,
};
use crate::review::ReviewView;
use crate::review::comments::Comment;
use crate::review::named_diffs::DiffParts;

#[derive(Default, PartialEq, Serialize, Deserialize)]
pub struct Drafts {
    pub comments: Vec<DraftLine>,
    pub replies: BTreeMap<String, String>,
    pub reply_boxes: BTreeMap<String, String>,
    #[serde(default)]
    pub resolves: BTreeSet<String>,
    pub editor: Option<DraftLine>,
    pub message: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub diffs: BTreeMap<String, Drafts>,
}

#[derive(PartialEq, Serialize, Deserialize)]
pub struct DraftLine {
    pub path: String,
    pub side: Side,
    pub line: u32,
    pub start: Option<DraftPosition>,
    pub body: String,
}

#[derive(PartialEq, Serialize, Deserialize)]
pub struct DraftPosition {
    pub side: Side,
    pub line: u32,
}

pub fn find_drafts_path(load: Option<&str>) -> Option<PathBuf> {
    find_cache_path("drafts", load)
}

pub fn find_viewed_path(load: Option<&str>) -> Option<PathBuf> {
    find_cache_path("viewed", load)
}

fn find_cache_path(kind: &str, load: Option<&str>) -> Option<PathBuf> {
    let load = load?;
    let mut hasher = DefaultHasher::new();
    env::current_dir().ok().hash(&mut hasher);
    load.hash(&mut hasher);
    Some(env::temp_dir().join(format!("dinoculus-{kind}-{:016x}.json", hasher.finish())))
}

pub fn read_drafts(path: &Path) -> Drafts {
    fs::read_to_string(path)
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
        .unwrap_or_default()
}

pub fn write_drafts(path: &Path, drafts: &Drafts) {
    if *drafts == Drafts::default() {
        fs::remove_file(path).ok();
    } else if let Ok(content) = serde_json::to_string(drafts) {
        fs::write(path, content).ok();
    }
}

pub fn split_drafts(drafts: Drafts, names: &[Option<String>]) -> (Vec<Drafts>, Drafts) {
    let Drafts {
        comments,
        editor,
        mut diffs,
        ..
    } = drafts;
    let per_diff = match names {
        [None] => vec![Drafts {
            comments,
            editor,
            ..Drafts::default()
        }],
        _ => names
            .iter()
            .flatten()
            .map(|name| diffs.remove(name).unwrap_or_default())
            .collect(),
    };
    let shared = Drafts {
        comments: Vec::new(),
        editor: None,
        diffs: BTreeMap::new(),
        ..drafts
    };
    (per_diff, shared)
}

pub fn read_viewed(path: &Path) -> BTreeMap<String, u64> {
    fs::read_to_string(path)
        .ok()
        .and_then(|content| serde_json::from_str(&content).ok())
        .unwrap_or_default()
}

pub fn write_viewed(path: &Path, viewed: &BTreeMap<String, u64>) {
    if viewed.is_empty() {
        fs::remove_file(path).ok();
    } else if let Ok(content) = serde_json::to_string(viewed) {
        fs::write(path, content).ok();
    }
}

impl ReviewView {
    pub fn restore_drafts(
        &mut self,
        editor: Option<(LineRef, Comment)>,
        message: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((anchor, comment)) = editor {
            self.show_comment_editor(comment.start, anchor, &comment.body, window, cx);
        }
        if let Some(message) = message {
            self.show_submit_modal(&message, window, cx);
        }
    }

    pub fn save_drafts(&self, cx: &App) {
        let Some(path) = self.drafts_path.as_deref() else {
            return;
        };
        let shared = Drafts {
            replies: self.replies.clone(),
            resolves: self.resolves.clone(),
            reply_boxes: self
                .list_diffs()
                .flat_map(|parts| parts.threads.iter())
                .map(|placed| {
                    let panel = placed.reply.read(cx).text();
                    let text = if panel.len() == 0 {
                        placed.inline_reply.read(cx).text()
                    } else {
                        panel
                    };
                    (placed.thread.id.clone(), text.to_string())
                })
                .filter(|(_, text)| !text.is_empty())
                .collect(),
            message: self
                .submit_modal
                .as_ref()
                .map(|modal| modal.read(cx).text().to_string()),
            ..Drafts::default()
        };
        let mut diffs = self
            .list_diffs()
            .map(|parts| (parts.name, self.describe_drafts(parts, cx)));
        let drafts = match diffs.next() {
            Some((None, single)) => Drafts {
                comments: single.comments,
                editor: single.editor,
                ..shared
            },
            first => Drafts {
                diffs: first
                    .into_iter()
                    .chain(diffs)
                    .filter(|(_, drafts)| *drafts != Drafts::default())
                    .filter_map(|(name, drafts)| Some((name?.to_string(), drafts)))
                    .collect(),
                ..shared
            },
        };
        write_drafts(path, &drafts);
    }

    fn describe_drafts(&self, parts: DiffParts<'_>, cx: &App) -> Drafts {
        Drafts {
            comments: parts
                .comments
                .iter()
                .filter_map(|(anchor, comment)| {
                    describe_line(parts.files, comment.start, *anchor, comment.body.clone())
                })
                .collect(),
            editor: self
                .editor
                .as_ref()
                .filter(|_| parts.active)
                .and_then(|editor| {
                    let badge = editor.badge.map(build_badge_markdown).unwrap_or_default();
                    let text = editor.input.read(cx).text();
                    describe_line(
                        parts.files,
                        editor.start,
                        editor.anchor,
                        format!("{badge}{text}"),
                    )
                }),
            ..Drafts::default()
        }
    }

    pub fn save_viewed(&self) {
        let Some(path) = self.viewed_path.as_deref() else {
            return;
        };
        let viewed = self
            .list_diffs()
            .flat_map(|parts| {
                parts
                    .files
                    .iter()
                    .filter(move |file| parts.viewed_files.contains(&file.path))
                    .map(|file| (file.path.to_string(), fingerprint_file(file)))
            })
            .collect();
        write_viewed(path, &viewed);
    }
}

pub fn find_viewed_files(
    viewed: &BTreeMap<String, u64>,
    files: &[FileDiff],
) -> HashSet<SharedString> {
    viewed
        .iter()
        .map(|(path, fingerprint)| (SharedString::from(path.clone()), fingerprint))
        .filter(|(path, fingerprint)| {
            find_file(files, path).is_some_and(|file| fingerprint_file(file) == **fingerprint)
        })
        .map(|(path, _)| path)
        .collect()
}

pub fn drop_changed_viewed(
    viewed: &mut HashSet<SharedString>,
    collapsed: &mut HashSet<SharedString>,
    old_files: &[FileDiff],
    new_files: &[FileDiff],
) {
    viewed.retain(|path| {
        let unchanged = find_file(old_files, path)
            .zip(find_file(new_files, path))
            .is_some_and(|(old, new)| old == new);
        if !unchanged {
            collapsed.remove(path);
        }
        unchanged
    });
}

fn fingerprint_file(file: &FileDiff) -> u64 {
    let mut hasher = DefaultHasher::new();
    file.hash(&mut hasher);
    hasher.finish()
}

pub fn remap_comments(
    old_files: &[FileDiff],
    new_files: &[FileDiff],
    comments: BTreeMap<LineRef, Comment>,
) -> BTreeMap<LineRef, Comment> {
    comments
        .into_iter()
        .filter_map(|(anchor, comment)| {
            describe_line(old_files, comment.start, anchor, comment.body)
                .and_then(|draft| locate_comment(new_files, draft))
        })
        .collect()
}

fn describe_position(line: &DiffLine) -> Option<DraftPosition> {
    let (side, line) = get_line_position(line);
    Some(DraftPosition { side, line: line? })
}

pub fn describe_line(
    files: &[FileDiff],
    start: LineRef,
    anchor: LineRef,
    body: String,
) -> Option<DraftLine> {
    let file = &files[anchor.file];
    let lines = &file.hunks[anchor.hunk].lines;
    let DraftPosition { side, line } = describe_position(&lines[anchor.line])?;
    let start = if start == anchor {
        None
    } else {
        Some(describe_position(&lines[start.line])?)
    };
    Some(DraftLine {
        path: file.path.to_string(),
        side,
        line,
        start,
        body,
    })
}

pub fn locate_comment(files: &[FileDiff], draft: DraftLine) -> Option<(LineRef, Comment)> {
    let file = find_file_index(files, &draft.path)?;
    let anchor = find_line(files, file, draft.side, draft.line)?;
    let start = draft
        .start
        .map_or(Some(anchor), |start| {
            find_line(files, file, start.side, start.line)
        })
        .filter(|start| start.hunk == anchor.hunk && start.line <= anchor.line)?;
    Some((
        anchor,
        Comment {
            start,
            body: draft.body,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::parse_diff;

    fn format_file_diff(path: &str, added: &str) -> String {
        format!(
            "diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n-old\n+{added}\n"
        )
    }

    #[test]
    fn drops_viewed_marks_of_changed_files_only() {
        let old_files = parse_diff(
            &[
                format_file_diff("a.rs", "new"),
                format_file_diff("b.rs", "new"),
            ]
            .concat(),
        );
        let new_files = parse_diff(
            &[
                format_file_diff("0.rs", "new"),
                format_file_diff("a.rs", "new"),
                format_file_diff("b.rs", "newer"),
            ]
            .concat(),
        );
        let mut viewed = HashSet::from([SharedString::from("a.rs"), SharedString::from("b.rs")]);
        let mut collapsed = HashSet::from([
            SharedString::from("0.rs"),
            SharedString::from("a.rs"),
            SharedString::from("b.rs"),
        ]);
        drop_changed_viewed(&mut viewed, &mut collapsed, &old_files, &new_files);
        assert_eq!(viewed, HashSet::from([SharedString::from("a.rs")]));
        assert_eq!(
            collapsed,
            HashSet::from([SharedString::from("0.rs"), SharedString::from("a.rs")])
        );
    }
}
