use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::load::Side;

#[derive(Default, PartialEq, Serialize, Deserialize)]
pub struct Drafts {
    pub comments: Vec<DraftLine>,
    pub replies: BTreeMap<String, String>,
    pub reply_boxes: BTreeMap<String, String>,
    #[serde(default)]
    pub resolves: BTreeSet<String>,
    pub editor: Option<DraftLine>,
    pub message: Option<String>,
}

#[derive(PartialEq, Serialize, Deserialize)]
pub struct DraftLine {
    pub path: String,
    pub side: Side,
    pub line: u32,
    #[serde(default)]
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
