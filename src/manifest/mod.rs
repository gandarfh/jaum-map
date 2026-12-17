//! Step 1b: read each manifest into packages — what a package is called and
//! what it asks for. One reader per ecosystem; everything they return has
//! the same shape, so linking does not care which ecosystem a package is in.

mod cargo;
mod dune;
mod gomod;
mod npm;
mod python;

use std::path::{Component, Path, PathBuf};

/// One thing a package depends on, as the manifest spells it.
#[derive(Debug, Clone)]
pub struct Require {
    pub name: String,
    /// A local path the manifest points to (Cargo `path`, Go `replace`,
    /// npm `file:`), already joined to the manifest's directory.
    pub path: Option<PathBuf>,
    /// A git URL the manifest points to (Cargo `git`).
    pub url: Option<String>,
    /// (line, text) in the manifest.
    pub evidence: Vec<(usize, String)>,
}

#[derive(Debug, Clone)]
pub struct Package {
    /// "cargo", "go", "npm", "python", "dune".
    pub ecosystem: &'static str,
    pub name: String,
    /// Other names the same package answers to (Cargo `[lib] name`, dune
    /// `public_name`).
    pub aliases: Vec<String>,
    /// "library", "binary", "executable", "module", ...
    pub kind: String,
    pub dir: PathBuf,
    pub manifest: PathBuf,
    pub line: usize,
    pub requires: Vec<Require>,
    /// The manifest itself says this is a test (a dune `test` stanza).
    pub test: bool,
}

/// Read one manifest file. A file this scan cannot parse yields nothing.
pub fn read(path: &Path) -> Vec<Package> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let dir = path.parent().unwrap_or(Path::new("."));
    match path.file_name().and_then(|n| n.to_str()) {
        Some("Cargo.toml") => cargo::read(path, dir, &text),
        Some("go.mod") => gomod::read(path, dir, &text),
        Some("package.json") => npm::read(path, dir, &text),
        Some("pyproject.toml") => python::read(path, dir, &text),
        Some("dune") => dune::read(path, dir, &text),
        _ => Vec::new(),
    }
}

/// First line (1-based) matching `pred`, with its trimmed text.
pub(crate) fn line_of(text: &str, pred: impl Fn(&str) -> bool) -> (usize, String) {
    text.lines()
        .enumerate()
        .find(|(_, l)| pred(l))
        .map(|(i, l)| (i + 1, l.trim().to_string()))
        .unwrap_or((1, String::new()))
}

/// Resolve `.` and `..` without touching the disk (the target may not exist).
pub fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}
