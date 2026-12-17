//! Just enough git to place repos: find their `origin` remote and recognize
//! worktrees. Reads `.git` directly instead of shelling out to `git`.

use std::fs;
use std::path::Path;

/// The `origin` remote URL from `<repo>/.git/config`, if any.
pub fn origin_url(repo: &Path) -> Option<String> {
    let cfg = fs::read_to_string(repo.join(".git").join("config")).ok()?;
    let mut in_origin = false;
    for line in cfg.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            in_origin = t == r#"[remote "origin"]"#;
            continue;
        }
        if in_origin {
            if let Some((key, value)) = t.split_once('=') {
                if key.trim() == "url" {
                    return Some(value.trim().to_string());
                }
            }
        }
    }
    None
}

/// Reduce the many spellings of a git URL to `host/owner/repo`, so
/// `git@github.com:o/r.git` and `https://github.com/o/r` compare equal.
pub fn normalize_url(url: &str) -> String {
    let mut u = url.trim();
    for scheme in ["git+https://", "git+ssh://", "https://", "http://", "ssh://", "git://"] {
        if let Some(rest) = u.strip_prefix(scheme) {
            u = rest;
            break;
        }
    }
    let mut u = u.to_string();
    // Drop a `user@` in front of the host.
    if let Some(at) = u.find('@') {
        if !u[..at].contains('/') {
            u = u[at + 1..].to_string();
        }
    }
    // scp-like `host:owner/repo`.
    if let Some(colon) = u.find(':') {
        if !u[..colon].contains('/') {
            u = format!("{}/{}", &u[..colon], &u[colon + 1..]);
        }
    }
    u.trim_end_matches('/')
        .trim_end_matches(".git")
        .to_lowercase()
}

/// For a directory whose `.git` is a file (a worktree), the repo it belongs
/// to, read from the `gitdir:` line.
pub fn worktree_of(dot_git_file: &Path) -> Option<String> {
    let text = fs::read_to_string(dot_git_file).ok()?;
    let gitdir = text.lines().find_map(|l| l.strip_prefix("gitdir:"))?.trim();
    // `<repo>/.git/worktrees/<name>` -> `<repo>`
    let p = Path::new(gitdir);
    let repo = p.ancestors().find(|a| a.file_name().is_some_and(|n| n == ".git"))?;
    Some(repo.parent()?.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_normalize_to_the_same_key() {
        let want = "github.com/tono-lang/tree-sitter-tono";
        assert_eq!(normalize_url("git@github.com:tono-lang/tree-sitter-tono.git"), want);
        assert_eq!(normalize_url("https://github.com/tono-lang/tree-sitter-tono"), want);
        assert_eq!(normalize_url("ssh://git@github.com/tono-lang/tree-sitter-tono.git/"), want);
    }
}
