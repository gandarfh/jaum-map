//! Step 1a: walk the folder and find what is in it — git repos, manifest
//! files — without reading any of them yet. Respects `.gitignore`, skips
//! build output, and leaves git worktrees out (they duplicate a repo).

use crate::git;
use ignore::WalkBuilder;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Directories that only ever hold dependencies or build output.
const SKIP_DIRS: &[&str] = &["node_modules", "target", "_build", ".git"];

/// File names that declare a package, in any ecosystem this scan reads.
pub const MANIFESTS: &[&str] = &["Cargo.toml", "go.mod", "package.json", "pyproject.toml", "dune"];

#[derive(Debug, Default)]
pub struct Discovery {
    /// Directories that are the root of a git repo (have a `.git` directory).
    pub repos: Vec<PathBuf>,
    pub manifests: Vec<PathBuf>,
    /// Worktrees found and skipped: (path, repo they belong to).
    pub worktrees: Vec<(PathBuf, String)>,
}

pub fn discover(root: &Path) -> Discovery {
    let worktrees: Arc<Mutex<Vec<(PathBuf, String)>>> = Arc::default();
    let seen = Arc::clone(&worktrees);

    let mut walk = WalkBuilder::new(root);
    walk.hidden(true)
        .git_ignore(true)
        .git_exclude(true)
        .require_git(false)
        .parents(false)
        .sort_by_file_name(|a, b| a.cmp(b))
        .filter_entry(move |entry| {
            if !entry.file_type().is_some_and(|t| t.is_dir()) {
                return true;
            }
            if SKIP_DIRS.iter().any(|d| entry.file_name() == *d) {
                return false;
            }
            let dot_git = entry.path().join(".git");
            if dot_git.is_file() {
                let owner = git::worktree_of(&dot_git).unwrap_or_else(|| "?".into());
                seen.lock().unwrap().push((entry.path().to_path_buf(), owner));
                return false;
            }
            true
        });

    let mut found = Discovery::default();
    for entry in walk.build().flatten() {
        let path = entry.path();
        match entry.file_type() {
            Some(t) if t.is_dir() => {
                if path.join(".git").is_dir() {
                    found.repos.push(path.to_path_buf());
                }
            }
            Some(t) if t.is_file() => {
                if MANIFESTS.iter().any(|m| entry.file_name() == *m) {
                    found.manifests.push(path.to_path_buf());
                }
            }
            _ => {}
        }
    }
    found.worktrees = std::mem::take(&mut *worktrees.lock().unwrap());
    found
}
