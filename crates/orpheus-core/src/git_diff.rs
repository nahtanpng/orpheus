//! Difference between the base commit and what is on disk now.

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::worktree::git;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileStat {
    pub path: String,
    pub added: u32,
    pub removed: u32,
    pub untracked: bool,
}

const MAX_COUNT_BYTES: u64 = 2 * 1024 * 1024;
const MAX_PATCH_BYTES: usize = 1024 * 1024;

fn untracked(dir: &Path) -> Result<Vec<String>> {
    let out = git(dir, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    Ok(out
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect())
}

fn count_lines(path: &Path) -> u32 {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_file() && m.len() <= MAX_COUNT_BYTES => std::fs::read(path)
            .ok()
            .filter(|b| !b.contains(&0))
            .map_or(0, |b| String::from_utf8_lossy(&b).lines().count() as u32),
        _ => 0,
    }
}

pub fn stats(dir: &Path, base: &str) -> Result<Vec<FileStat>> {
    let out = git(
        dir,
        &["diff", "--numstat", "--no-renames", "-z", base, "--"],
    )?;
    let mut files: Vec<FileStat> = out
        .split('\0')
        .filter_map(|record| {
            let mut parts = record.splitn(3, '\t');
            let added = parts.next()?;
            let removed = parts.next()?;
            let path = parts.next()?;
            Some(FileStat {
                path: path.to_string(),
                // Binary files show up as "-".
                added: added.parse().unwrap_or(0),
                removed: removed.parse().unwrap_or(0),
                untracked: false,
            })
        })
        .collect();
    for path in untracked(dir)? {
        let added = count_lines(&dir.join(&path));
        files.push(FileStat {
            path,
            added,
            removed: 0,
            untracked: true,
        });
    }
    Ok(files)
}

pub fn patch(dir: &Path, base: &str) -> Result<String> {
    // The interface reads the `a/` and `b/` prefixes, which `diff.mnemonicPrefix`
    // and `diff.noprefix` would change.
    let args = [
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        base,
        "--",
    ];
    let mut text = git(dir, &args)?;
    for path in untracked(dir)? {
        if text.len() > MAX_PATCH_BYTES {
            break;
        }
        let lines = count_lines(&dir.join(&path));
        text.push_str(&format!(
            "diff --git a/{path} b/{path}\nnew file ({lines} lines)\n"
        ));
        if lines > 0
            && let Ok(content) = std::fs::read_to_string(dir.join(&path))
        {
            for line in content.lines() {
                text.push('+');
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    if text.len() > MAX_PATCH_BYTES {
        let mut cut = MAX_PATCH_BYTES;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        text.push_str("\n… diff truncated (larger than 1 MiB)\n");
    }
    Ok(text)
}
