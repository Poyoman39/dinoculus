use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::attention::Attention;
use crate::command::{TIMEOUT, run_shell};
use crate::diff::{FileDiff, Side, parse_diff};

#[derive(Debug, PartialEq, Deserialize)]
pub struct Mode {
    pub label: String,
    pub accent: String,
    pub empty_hint: String,
    pub submit_label: String,
    #[serde(default)]
    pub events: Vec<String>,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Refs {
    pub head: String,
    pub base: String,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Link {
    pub label: String,
    pub url: String,
}

#[derive(Debug, PartialEq, Deserialize)]
pub struct Thread {
    pub id: String,
    pub path: String,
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
struct LoadOutput {
    version: Option<u64>,
    title: String,
    mode: Mode,
    refs: Refs,
    link: Option<Link>,
    diff: String,
    #[serde(default)]
    threads: Vec<Thread>,
    #[serde(default)]
    images: Vec<ImagePair>,
    #[serde(default)]
    sources: Vec<ImagePair>,
    viewer: Option<String>,
    #[serde(default)]
    attention: Vec<Attention>,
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
    pub link: Option<Link>,
    pub files: Arc<[FileDiff]>,
    pub previews: Vec<Option<Preview>>,
    pub sources: Arc<[Option<Preview>]>,
    pub viewer: Option<String>,
    pub attention: Vec<Attention>,
}

pub struct Loaded {
    pub review: Review,
    pub threads: Vec<Thread>,
}

pub fn load_review(command: &str) -> Result<Loaded, String> {
    parse_load_output(&run_shell(command, None, Some(TIMEOUT))?)
}

pub fn load_raw(content: &str, title: &str) -> Result<Loaded, String> {
    if content.trim_start().starts_with('{') {
        parse_load_output(content)
    } else {
        serde_json::from_value(build_local_changes_load(title, content))
            .map_err(format_load_error)
            .and_then(read_load_output)
    }
}

pub fn build_local_changes_load(title: &str, diff: &str) -> Value {
    json!({
        "version": LOAD_FORMAT,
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

const LOAD_FORMAT: u64 = 1;

fn parse_load_output(text: &str) -> Result<Loaded, String> {
    serde_json::from_str(text)
        .map_err(format_load_error)
        .and_then(read_load_output)
}

fn format_load_error(error: serde_json::Error) -> String {
    format!("unexpected load output: {error}")
}

fn read_load_output(output: LoadOutput) -> Result<Loaded, String> {
    let version = output.version.unwrap_or(LOAD_FORMAT);
    if version > LOAD_FORMAT {
        return Err(format!(
            "load format {version} is newer than this dinoculus, update it"
        ));
    }
    let files: Arc<[FileDiff]> = parse_diff(&output.diff).into();
    let previews = pair_files(&files, &output.images).collect();
    let sources = pair_files(&files, &output.sources).collect();
    Ok(Loaded {
        review: Review {
            title: output.title,
            mode: output.mode,
            refs: output.refs,
            link: output.link,
            files,
            previews,
            sources,
            viewer: output.viewer,
            attention: output.attention,
        },
        threads: output.threads,
    })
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
    fn checks_load_format_version() {
        let body = r#""title": "t", "mode": { "label": "l", "accent": "violet", "empty_hint": "h", "submit_label": "s", "events": [] }, "refs": { "head": "h", "base": "b" }, "diff": """#;
        let results: Vec<Result<(), String>> = ["", r#""version": 1,"#, r#""version": 2,"#]
            .iter()
            .map(|version| parse_load_output(&format!("{{{version} {body}}}")).map(|_| ()))
            .collect();
        assert_eq!(
            results,
            vec![
                Ok(()),
                Ok(()),
                Err("load format 2 is newer than this dinoculus, update it".to_string())
            ]
        );
    }

    #[test]
    fn detects_load_json_after_leading_whitespace() {
        let text = r#"
  {"title": "from json", "mode": { "label": "l", "accent": "green", "empty_hint": "h", "submit_label": "s", "events": [] }, "refs": { "head": "h", "base": "b" }, "diff": ""}"#;
        let title = load_raw(text, "stdin").map(|loaded| loaded.review.title);
        assert_eq!(title, Ok("from json".to_string()));
    }

    #[test]
    fn wraps_plain_diff_as_local_changes() {
        let diff = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1 +1 @@\n-old\n+new\n";
        let Loaded { review, .. } =
            load_raw(diff, "change.patch").expect("plain diff did not load");
        let paths: Vec<&str> = review.files.iter().map(|file| file.path.as_ref()).collect();
        assert_eq!(
            (review.title.as_str(), review.mode.label.as_str(), paths),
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
  "link": { "label": "#21815", "url": "https://github.com/o/r/pull/21815" },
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
        let Loaded { review, threads } =
            parse_load_output(text).expect("load output did not parse");
        assert_eq!(review.title, "#21815 Fix totals");
        assert_eq!(
            review.mode,
            Mode {
                label: "GitHub · #21815 by oziks".to_string(),
                accent: "green".to_string(),
                empty_hint:
                    "Click + next to a line to comment. Comments become a GitHub review on #21815."
                        .to_string(),
                submit_label: "Submit review".to_string(),
                events: vec!["COMMENT".to_string(), "REQUEST_CHANGES".to_string()],
            }
        );
        assert_eq!(
            review.refs,
            Refs {
                head: "fix-totals".to_string(),
                base: "main".to_string()
            }
        );
        assert_eq!(
            review.link,
            Some(Link {
                label: "#21815".to_string(),
                url: "https://github.com/o/r/pull/21815".to_string()
            })
        );
        let paths: Vec<&str> = review.files.iter().map(|file| file.path.as_ref()).collect();
        assert_eq!(paths, vec!["src/a.rs", "logo.png"]);
        assert_eq!(
            review.previews,
            vec![
                None,
                Some(Preview {
                    old: Some(Arc::from(Path::new("/tmp/old/logo.png"))),
                    new: None,
                }),
            ]
        );
        assert_eq!(
            threads,
            vec![
                Thread {
                    id: "PRRT_1".to_string(),
                    path: "src/a.rs".to_string(),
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
                    line: None,
                    side: Side::Left,
                    resolved: true,
                    comments: Vec::new(),
                },
            ]
        );
    }
}
