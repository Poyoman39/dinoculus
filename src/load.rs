use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use gpui::SharedString;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::attention::{Attention, ReviewStep};
use crate::command::run_shell_with_steps;
use crate::diff::{
    DiffLine, FileDiff, FileStatus, Hunk, LineKind, Side, build_line, find_file_index, find_line,
    parse_file, split_diff,
};

#[derive(Debug, PartialEq, Deserialize)]
pub struct Mode {
    pub label: String,
    pub accent: String,
    pub empty_hint: String,
    pub submit_label: String,
    #[serde(default)]
    pub events: Vec<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    pub outputs: Outputs,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Outputs {
    pub stdout: String,
    pub submit: String,
}

impl Default for Outputs {
    fn default() -> Self {
        Self {
            stdout: "stdout".to_string(),
            submit: "submit".to_string(),
        }
    }
}

#[derive(Debug, Default, PartialEq, Deserialize)]
pub struct Refs {
    pub head: String,
    pub base: String,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Thread {
    pub id: String,
    pub path: String,
    pub start_line: Option<u32>,
    pub line: Option<u32>,
    pub side: Side,
    pub resolved: bool,
    pub comments: Vec<ThreadComment>,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct ThreadComment {
    pub author: String,
    pub body: String,
    pub created_at: String,
}

#[derive(Deserialize)]
struct ImagePair {
    path: String,
    old: Option<PathBuf>,
    new: Option<PathBuf>,
}

#[derive(Deserialize)]
struct Origin {
    path: String,
    hunk: usize,
    origin: String,
}

#[derive(Serialize, Deserialize)]
pub struct FolderFile {
    pub path: String,
    pub source: PathBuf,
}

#[derive(Deserialize)]
struct LoadOutput {
    version: Option<u64>,
    title: String,
    mode: Mode,
    refs: Option<Refs>,
    diff: Option<String>,
    #[serde(default)]
    threads: Vec<Thread>,
    #[serde(default)]
    images: Vec<ImagePair>,
    #[serde(default)]
    sources: Vec<ImagePair>,
    viewer: Option<String>,
    #[serde(default)]
    attention: Vec<Attention>,
    #[serde(default)]
    steps: Vec<ReviewStep>,
    #[serde(default)]
    origins: Vec<Origin>,
    diffs: Option<Vec<NamedDiffOutput>>,
    selected: Option<String>,
    folder: Option<Vec<FolderFile>>,
    #[serde(rename = "link")]
    _link: Option<Value>,
}

#[derive(Deserialize)]
struct NamedDiffOutput {
    name: String,
    #[serde(flatten)]
    content: DiffOutput,
}

#[derive(Deserialize)]
struct DiffOutput {
    refs: Refs,
    diff: String,
    #[serde(default)]
    threads: Vec<Thread>,
    #[serde(default)]
    images: Vec<ImagePair>,
    #[serde(default)]
    sources: Vec<ImagePair>,
    #[serde(default)]
    attention: Vec<Attention>,
    #[serde(default)]
    steps: Vec<ReviewStep>,
    #[serde(default)]
    origins: Vec<Origin>,
}

#[derive(Debug, PartialEq)]
pub struct Preview {
    pub old: Option<Arc<Path>>,
    pub new: Option<Arc<Path>>,
}

#[derive(Debug, PartialEq)]
pub struct Review {
    pub title: String,
    pub mode: Mode,
    pub refs: Refs,
    pub files: Arc<[FileDiff]>,
    pub previews: Vec<Option<Preview>>,
    pub sources: Arc<[Option<Preview>]>,
    pub origins: HashMap<(usize, usize), SharedString>,
    pub viewer: Option<String>,
    pub folder: bool,
}

#[derive(Debug, PartialEq)]
pub struct Diff {
    pub name: Option<String>,
    pub refs: Refs,
    pub files: Arc<[FileDiff]>,
    pub previews: Vec<Option<Preview>>,
    pub sources: Arc<[Option<Preview>]>,
    pub origins: HashMap<(usize, usize), SharedString>,
    pub attention: Vec<Attention>,
    pub steps: Vec<ReviewStep>,
    pub threads: Vec<Thread>,
}

pub enum LoadStep {
    Running {
        started: Instant,
        step: Option<String>,
    },
    Reading,
    ParsingOutput,
    ParsingFiles {
        parsed: usize,
        total: usize,
    },
}

pub struct Loaded {
    pub title: String,
    pub mode: Mode,
    pub viewer: Option<String>,
    pub diffs: Vec<Diff>,
    pub selected: usize,
    pub folder: bool,
}

pub struct LoadCheck {
    pub unknown_keys: Vec<String>,
    pub errors: Vec<String>,
}

pub fn load_review(command: &str, report: &dyn Fn(LoadStep)) -> Result<Loaded, String> {
    let started = Instant::now();
    report(LoadStep::Running {
        started,
        step: None,
    });
    let output = run_shell_with_steps(command, None, None, &|step| {
        report(LoadStep::Running {
            started,
            step: Some(step.to_string()),
        })
    })?;
    parse_load_output(&output, report)
}

pub fn load_raw(content: &str, title: &str, report: &dyn Fn(LoadStep)) -> Result<Loaded, String> {
    if is_load_json(content) {
        parse_load_output(content, report)
    } else {
        serde_json::from_value(build_local_changes_load(title, content))
            .map_err(format_load_error)
            .and_then(|output| read_load_output(output, report))
    }
}

pub fn check_raw(content: &str, title: &str) -> LoadCheck {
    if is_load_json(content) {
        check_load(content)
    } else {
        LoadCheck {
            unknown_keys: Vec::new(),
            errors: load_raw(content, title, &|_| {})
                .err()
                .into_iter()
                .collect(),
        }
    }
}

pub fn check_load(content: &str) -> LoadCheck {
    let mut unknown_keys = Vec::new();
    let mut deserializer = serde_json::Deserializer::from_str(content);
    let loaded = serde_ignored::deserialize(&mut deserializer, |path| {
        unknown_keys.push(path.to_string())
    })
    .and_then(|output| deserializer.end().map(|()| output))
    .map_err(format_load_error)
    .and_then(|output| read_load_output(output, &|_| {}));
    match loaded {
        Err(error) => LoadCheck {
            unknown_keys,
            errors: vec![error],
        },
        Ok(loaded) => {
            let value: Value = serde_json::from_str(content).unwrap_or_default();
            let ignored = ["diffs", "folder"]
                .into_iter()
                .find(|key| value.get(key).is_some_and(|item| !item.is_null()))
                .into_iter()
                .flat_map(|container| {
                    [
                        "threads",
                        "attention",
                        "steps",
                        "images",
                        "sources",
                        "origins",
                    ]
                    .into_iter()
                    .filter(|key| value.get(key).is_some())
                    .map(move |key| format!("{key}: ignored at top level with {container}"))
                })
                .collect::<Vec<String>>();
            let (diff_keys, outputs): (Vec<Vec<String>>, Vec<Option<DiffOutput>>) = value
                .get("diffs")
                .and_then(Value::as_array)
                .map_or_else(
                    || vec![(Vec::new(), DiffOutput::deserialize(&value).ok())],
                    |items| items.iter().enumerate().map(read_named_diff_keys).collect(),
                )
                .into_iter()
                .unzip();
            LoadCheck {
                unknown_keys: unknown_keys
                    .into_iter()
                    .chain(diff_keys.into_iter().flatten())
                    .collect(),
                errors: ignored
                    .into_iter()
                    .chain(
                        outputs
                            .iter()
                            .zip(&loaded.diffs)
                            .filter_map(|(output, diff)| {
                                output.as_ref().map(|output| (output, diff))
                            })
                            .flat_map(|(output, diff)| check_references(output, diff)),
                    )
                    .collect(),
            }
        }
    }
}

pub fn build_local_changes_load(title: &str, diff: &str) -> Value {
    json!({
        "version": 1,
        "title": title,
        "mode": {
            "label": "Local changes",
            "accent": "violet",
            "empty_hint": "Click + next to a line to comment. Feedback prints to stdout.",
            "submit_label": "Send feedback",
            "events": []
        },
        "refs": { "head": "working tree", "base": "HEAD" },
        "diff": diff
    })
}

pub fn build_folder_load(title: &str, files: &[FolderFile]) -> Value {
    json!({
        "version": 3,
        "title": title,
        "mode": {
            "label": "Folder",
            "accent": "violet",
            "empty_hint": "Click + next to a line to comment.",
            "submit_label": "Send feedback",
            "events": []
        },
        "folder": files
    })
}

fn is_load_json(content: &str) -> bool {
    content.trim_start().starts_with('{')
}

fn read_named_diff_keys((index, item): (usize, &Value)) -> (Vec<String>, Option<DiffOutput>) {
    let mut keys = Vec::new();
    let output = serde_ignored::deserialize(item, |path| keys.push(path.to_string())).ok();
    (
        keys.into_iter()
            .filter(|key| key != "name")
            .map(|key| format!("diffs.{index}.{key}"))
            .collect(),
        output,
    )
}

fn check_references(output: &DiffOutput, diff: &Diff) -> Vec<String> {
    let files = diff.files.as_ref();
    let prefix = diff
        .name
        .as_ref()
        .map(|name| format!("diff \"{name}\": "))
        .unwrap_or_default();
    let listed: Vec<&String> = output.steps.iter().flat_map(|step| &step.files).collect();
    let attention = output
        .attention
        .iter()
        .flat_map(|item| check_attention(files, item));
    let origins = output
        .origins
        .iter()
        .filter_map(|origin| check_hunk("origins", files, &origin.path, origin.hunk));
    let missing_steps = listed
        .iter()
        .filter(|path| find_file_index(files, path).is_none())
        .map(|path| format!("steps: {path} is not in the diff"));
    let repeated_steps = listed
        .iter()
        .enumerate()
        .filter(|(index, path)| !listed[..*index].contains(path))
        .filter(|(_, path)| {
            output
                .steps
                .iter()
                .filter(|step| step.files.contains(path))
                .count()
                > 1
        })
        .map(|(_, path)| format!("steps: {path} is listed in more than one step"));
    let pairs = output
        .images
        .iter()
        .map(|pair| ("images", pair))
        .chain(output.sources.iter().map(|pair| ("sources", pair)))
        .filter(|(_, pair)| find_file_index(files, &pair.path).is_none())
        .map(|(field, pair)| format!("{field}: {} is not in the diff", pair.path));
    attention
        .chain(origins)
        .chain(missing_steps)
        .chain(repeated_steps)
        .chain(pairs)
        .map(|error| format!("{prefix}{error}"))
        .collect()
}

fn check_attention<'a>(
    files: &'a [FileDiff],
    item: &'a Attention,
) -> impl Iterator<Item = String> + 'a {
    let lines = find_file_index(files, &item.path)
        .into_iter()
        .flat_map(move |file| {
            item.lines
                .iter()
                .filter(move |flagged| find_line(files, file, flagged.side, flagged.line).is_none())
        })
        .map(|flagged| {
            format!(
                "attention: {} has no line {} on side {}",
                item.path,
                flagged.line,
                get_side_name(flagged.side)
            )
        });
    check_hunk("attention", files, &item.path, item.hunk)
        .into_iter()
        .chain(lines)
}

fn check_hunk(field: &str, files: &[FileDiff], path: &str, hunk: usize) -> Option<String> {
    match find_file_index(files, path) {
        None => Some(format!("{field}: {path} is not in the diff")),
        Some(file) => {
            let count = files[file].hunks.len();
            (hunk >= count).then(|| {
                format!("{field}: {path} hunk {hunk} is out of range, the file has {count} hunks")
            })
        }
    }
}

fn get_side_name(side: Side) -> &'static str {
    match side {
        Side::Left => "LEFT",
        Side::Right => "RIGHT",
    }
}

const LOAD_FORMAT: u64 = 3;

fn parse_load_output(text: &str, report: &dyn Fn(LoadStep)) -> Result<Loaded, String> {
    report(LoadStep::ParsingOutput);
    serde_json::from_str(text)
        .map_err(format_load_error)
        .and_then(|output| read_load_output(output, report))
}

fn format_load_error(error: serde_json::Error) -> String {
    format!("unexpected load output: {error}")
}

fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Option::unwrap_or_default)
}

fn read_load_output(output: LoadOutput, report: &dyn Fn(LoadStep)) -> Result<Loaded, String> {
    let version = output.version.unwrap_or(LOAD_FORMAT);
    if version > LOAD_FORMAT {
        return Err(format!(
            "load format {version} is newer than this dinoculus, update it"
        ));
    }
    let folder = output.folder.is_some();
    let diffs = match (output.folder, output.diffs, output.refs, output.diff) {
        (Some(files), None, None, None) => vec![read_folder(files, report)?],
        (None, Some(diffs), None, None) if !diffs.is_empty() => diffs
            .into_iter()
            .map(|named| read_diff(Some(named.name), named.content, report))
            .collect(),
        (None, None, Some(refs), Some(diff)) => vec![read_diff(
            None,
            DiffOutput {
                refs,
                diff,
                threads: output.threads,
                images: output.images,
                sources: output.sources,
                attention: output.attention,
                steps: output.steps,
                origins: output.origins,
            },
            report,
        )],
        _ => {
            return Err(
                "unexpected load output: expected `refs` and `diff`, a non-empty `diffs`, or `folder`"
                    .to_string(),
            );
        }
    };
    let selected = diffs
        .iter()
        .position(|diff| diff.name == output.selected)
        .unwrap_or(0);
    Ok(Loaded {
        title: output.title,
        mode: output.mode,
        viewer: output.viewer,
        diffs,
        selected,
        folder,
    })
}

fn read_folder(files: Vec<FolderFile>, report: &dyn Fn(LoadStep)) -> Result<Diff, String> {
    let total = files.len();
    let files: Arc<[FileDiff]> = files
        .into_iter()
        .enumerate()
        .map(|(parsed, file)| {
            report(LoadStep::ParsingFiles { parsed, total });
            read_folder_file(file)
        })
        .collect::<Result<Vec<FileDiff>, String>>()?
        .into();
    Ok(Diff {
        name: None,
        refs: Refs::default(),
        previews: files.iter().map(|_| None).collect(),
        sources: files.iter().map(|_| None).collect(),
        files,
        origins: HashMap::new(),
        attention: Vec::new(),
        steps: Vec::new(),
        threads: Vec::new(),
    })
}

fn read_folder_file(file: FolderFile) -> Result<FileDiff, String> {
    let bytes =
        fs::read(&file.source).map_err(|error| format!("{}: {error}", file.source.display()))?;
    Ok(build_source_file(
        file.path,
        &String::from_utf8_lossy(&bytes),
    ))
}

fn build_source_file(path: String, text: &str) -> FileDiff {
    let lines: Vec<DiffLine> = text
        .lines()
        .zip(1u32..)
        .map(|(content, number)| build_line(LineKind::Context, Some(number), Some(number), content))
        .collect();
    let count = lines.last().and_then(|line| line.new).unwrap_or(0);
    FileDiff {
        path: path.into(),
        status: FileStatus::Modified,
        added: 0,
        removed: 0,
        binary: false,
        hunks: (count > 0)
            .then(|| Hunk {
                header: format!("@@ -1,{count} +1,{count} @@").into(),
                old_range: 1..count + 1,
                new_range: 1..count + 1,
                lines,
            })
            .into_iter()
            .collect(),
    }
}

fn read_diff(name: Option<String>, output: DiffOutput, report: &dyn Fn(LoadStep)) -> Diff {
    let chunks: Vec<&str> = split_diff(&output.diff).collect();
    let total = chunks.len();
    let files: Arc<[FileDiff]> = chunks
        .into_iter()
        .enumerate()
        .map(|(parsed, chunk)| {
            report(LoadStep::ParsingFiles { parsed, total });
            parse_file(chunk)
        })
        .collect();
    let previews = pair_files(&files, &output.images).collect();
    let sources = pair_files(&files, &output.sources).collect();
    let origins = build_origins(&files, &output.origins);
    Diff {
        name,
        refs: output.refs,
        files,
        previews,
        sources,
        origins,
        attention: output.attention,
        steps: output.steps,
        threads: output.threads,
    }
}

fn build_origins(files: &[FileDiff], origins: &[Origin]) -> HashMap<(usize, usize), SharedString> {
    origins
        .iter()
        .filter_map(|item| {
            let file = find_file_index(files, &item.path)
                .filter(|&file| item.hunk < files[file].hunks.len())?;
            Some(((file, item.hunk), SharedString::from(item.origin.clone())))
        })
        .collect()
}

fn pair_files<'a>(
    files: &'a [FileDiff],
    pairs: &'a [ImagePair],
) -> impl Iterator<Item = Option<Preview>> + 'a {
    files.iter().map(|file| {
        pairs
            .iter()
            .find(|pair| pair.path == file.path.as_ref())
            .map(|pair| Preview {
                old: pair.old.as_deref().map(Arc::from),
                new: pair.new.as_deref().map(Arc::from),
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mode_outputs_with_defaults() {
        let outputs: Vec<Outputs> = [
            "",
            r#", "outputs": { "stdout": "omp", "submit": "GitHub" }"#,
            r#", "outputs": null"#,
        ]
        .iter()
        .map(|outputs| {
            let text = format!(
                r#"{{"title": "t", "mode": {{ "label": "l", "accent": "violet", "empty_hint": "h", "submit_label": "s", "events": []{outputs} }}, "refs": {{ "head": "h", "base": "b" }}, "diff": ""}}"#
            );
            parse_load_output(&text, &|_| {})
                .expect("load output did not parse")
                .mode
                .outputs
        })
        .collect();
        assert_eq!(
            outputs,
            vec![
                Outputs::default(),
                Outputs {
                    stdout: "omp".to_string(),
                    submit: "GitHub".to_string(),
                },
                Outputs::default(),
            ]
        );
    }

    #[test]
    fn checks_load_format_version() {
        let body = r#""title": "t", "mode": { "label": "l", "accent": "violet", "empty_hint": "h", "submit_label": "s", "events": [] }, "refs": { "head": "h", "base": "b" }, "diff": """#;
        let results: Vec<Result<(), String>> = [
            "",
            r#""version": 1,"#,
            r#""version": 2,"#,
            r#""version": 3,"#,
            r#""version": 4,"#,
        ]
        .iter()
        .map(|version| parse_load_output(&format!("{{{version} {body}}}"), &|_| {}).map(|_| ()))
        .collect();
        assert_eq!(
            results,
            vec![
                Ok(()),
                Ok(()),
                Ok(()),
                Ok(()),
                Err("load format 4 is newer than this dinoculus, update it".to_string())
            ]
        );
    }

    #[test]
    fn detects_load_json_after_leading_whitespace() {
        let text = r#"
  {"title": "from json", "mode": { "label": "l", "accent": "green", "empty_hint": "h", "submit_label": "s", "events": [] }, "refs": { "head": "h", "base": "b" }, "diff": ""}"#;
        let title = load_raw(text, "stdin", &|_| {}).map(|loaded| loaded.title);
        assert_eq!(title, Ok("from json".to_string()));
    }

    #[test]
    fn wraps_plain_diff_as_local_changes() {
        let diff = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1 @@\n-old\n+new\n";
        let Loaded {
            title, mode, diffs, ..
        } = load_raw(diff, "change.patch", &|_| {}).expect("plain diff did not load");
        let paths: Vec<&str> = diffs
            .iter()
            .flat_map(|diff| diff.files.iter())
            .map(|file| file.path.as_ref())
            .collect();
        assert_eq!(
            (title.as_str(), mode.label.as_str(), paths),
            ("change.patch", "Local changes", vec!["src/a.rs"])
        );
    }

    #[test]
    fn parses_full_load_output() {
        let text = r##"{
  "title": "#21815 Fix totals",
  "mode": {
    "label": "GitHub · #21815 by oziks",
    "accent": "green",
    "empty_hint": "Click + next to a line to comment. Comments become a GitHub review on #21815.",
    "submit_label": "Submit review",
    "events": ["COMMENT", "REQUEST_CHANGES"]
  },
  "refs": { "head": "fix-totals", "base": "main" },
  "diff": "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1 @@\n-old\n+new\ndiff --git a/logo.png b/logo.png\nBinary files a/logo.png and b/logo.png differ\n",
  "threads": [
    {
      "id": "PRRT_1",
      "path": "src/a.rs",
      "line": 1,
      "side": "RIGHT",
      "resolved": false,
      "comments": [
        { "author": "oziks", "body": "Why?", "created_at": "2026-12-03T10:00:00Z" }
      ]
    },
    { "id": "PRRT_2", "path": "src/a.rs", "line": null, "side": "LEFT", "resolved": true, "comments": [] }
  ],
  "images": [
    { "path": "logo.png", "old": "/tmp/old/logo.png", "new": null }
  ]
}"##;
        let Loaded {
            title, mode, diffs, ..
        } = parse_load_output(text, &|_| {}).expect("load output did not parse");
        let [diff] = diffs.as_slice() else {
            panic!("expected one diff, got {}", diffs.len());
        };
        assert_eq!(title, "#21815 Fix totals");
        assert_eq!(diff.name, None);
        assert_eq!(
            mode,
            Mode {
                label: "GitHub · #21815 by oziks".to_string(),
                accent: "green".to_string(),
                empty_hint:
                    "Click + next to a line to comment. Comments become a GitHub review on #21815."
                        .to_string(),
                submit_label: "Submit review".to_string(),
                events: vec!["COMMENT".to_string(), "REQUEST_CHANGES".to_string()],
                outputs: Outputs::default(),
            }
        );
        assert_eq!(
            diff.refs,
            Refs {
                head: "fix-totals".to_string(),
                base: "main".to_string()
            }
        );
        let paths: Vec<&str> = diff.files.iter().map(|file| file.path.as_ref()).collect();
        assert_eq!(paths, vec!["src/a.rs", "logo.png"]);
        assert_eq!(
            diff.previews,
            vec![
                None,
                Some(Preview {
                    old: Some(Arc::from(Path::new("/tmp/old/logo.png"))),
                    new: None,
                }),
            ]
        );
        assert_eq!(
            diff.threads,
            vec![
                Thread {
                    id: "PRRT_1".to_string(),
                    path: "src/a.rs".to_string(),
                    start_line: None,
                    line: Some(1),
                    side: Side::Right,
                    resolved: false,
                    comments: vec![ThreadComment {
                        author: "oziks".to_string(),
                        body: "Why?".to_string(),
                        created_at: "2026-12-03T10:00:00Z".to_string(),
                    }],
                },
                Thread {
                    id: "PRRT_2".to_string(),
                    path: "src/a.rs".to_string(),
                    start_line: None,
                    line: None,
                    side: Side::Left,
                    resolved: true,
                    comments: Vec::new(),
                },
            ]
        );
    }

    #[test]
    fn reads_named_diffs_and_rejects_a_load_without_diff() {
        let globals = r#""version": 2, "title": "t", "mode": { "label": "l", "accent": "violet", "empty_hint": "h", "submit_label": "s", "events": [] }"#;
        let named = format!(
            r#"{{{globals}, "diffs": [
  {{ "name": "Local", "refs": {{ "head": "working tree", "base": "HEAD" }}, "diff": "" }},
  {{ "name": "PR", "refs": {{ "head": "review-tool", "base": "origin/main" }}, "diff": "", "threads": [{{ "id": "PRRT_1", "path": "a.rs", "line": null, "side": "RIGHT", "resolved": false, "comments": [] }}] }}
]}}"#
        );
        let Loaded { diffs, .. } =
            parse_load_output(&named, &|_| {}).expect("named diffs did not parse");
        let summary: Vec<(Option<&str>, &str, usize)> = diffs
            .iter()
            .map(|diff| {
                (
                    diff.name.as_deref(),
                    diff.refs.base.as_str(),
                    diff.threads.len(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![(Some("Local"), "HEAD", 0), (Some("PR"), "origin/main", 1)]
        );
        let rejected: Vec<Option<String>> = [
            format!("{{{globals}}}"),
            format!(r#"{{{globals}, "diffs": []}}"#),
        ]
        .iter()
        .map(|text| parse_load_output(text, &|_| {}).err())
        .collect();
        let error = Some(
            "unexpected load output: expected `refs` and `diff`, a non-empty `diffs`, or `folder`"
                .to_string(),
        );
        assert_eq!(rejected, vec![error.clone(), error]);
    }

    #[test]
    fn reads_selected_diff_by_name_else_first() {
        let globals = r#""version": 2, "title": "t", "mode": { "label": "l", "accent": "violet", "empty_hint": "h", "submit_label": "s", "events": [] }"#;
        let diffs = r#""diffs": [
  { "name": "Local", "refs": { "head": "working tree", "base": "HEAD" }, "diff": "" },
  { "name": "PR", "refs": { "head": "review-tool", "base": "origin/main" }, "diff": "" }
]"#;
        let selected: Vec<usize> = [
            "",
            r#", "selected": null"#,
            r#", "selected": "Gone""#,
            r#", "selected": "PR""#,
        ]
        .iter()
        .map(|field| {
            parse_load_output(&format!("{{{globals}, {diffs}{field}}}"), &|_| {})
                .expect("named diffs did not parse")
                .selected
        })
        .collect();
        assert_eq!(selected, vec![0, 0, 0, 1]);
    }
}
