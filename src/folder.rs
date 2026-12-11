use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde_json::Value;

use crate::load::{FolderFile, build_folder_load};

const BINARY_PROBE: u64 = 8192;

pub fn print_folder_load(dir: &Path) -> ExitCode {
    match build_folder_json(dir) {
        Ok(load) => {
            println!("{load}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn build_folder_json(dir: &Path) -> Result<Value, String> {
    let root = fs::canonicalize(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let title = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let files: Vec<FolderFile> = list_files(&root)
        .into_iter()
        .map(|path| (root.join(&path), path))
        .filter(|(source, _)| is_text_file(source))
        .map(|(source, path)| FolderFile { path, source })
        .collect();
    Ok(build_folder_load(&title, &files))
}

fn list_files(root: &Path) -> BTreeSet<String> {
    list_git_files(root).unwrap_or_else(|| {
        walk_files(root)
            .iter()
            .filter_map(|path| path.strip_prefix(root).ok())
            .map(|path| path.to_string_lossy().into_owned())
            .collect()
    })
}

fn list_git_files(root: &Path) -> Option<BTreeSet<String>> {
    let output = Command::new("git")
        .args([
            "-c",
            "core.quotePath=false",
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .current_dir(root)
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    Some(
        String::from_utf8_lossy(&output.stdout)
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_string)
            .collect(),
    )
}

fn walk_files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name() != ".git")
        .flat_map(|entry| {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => walk_files(&path),
                Ok(kind) if kind.is_file() => vec![path],
                _ => Vec::new(),
            }
        })
        .collect()
}

fn is_text_file(path: &Path) -> bool {
    File::open(path)
        .and_then(|file| {
            let mut head = Vec::new();
            file.take(BINARY_PROBE).read_to_end(&mut head).map(|_| head)
        })
        .is_ok_and(|head| !head.contains(&0))
}
