//! The map: a generic graph of nodes and edges. Kinds are plain strings so
//! new kinds of things (and of links) can appear without changing this file.

use serde::Serialize;
use std::collections::BTreeMap;

/// Where a fact came from: a file (relative to the scan root), a line, and
/// the text on that line.
#[derive(Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Evidence {
    pub file: String,
    pub line: usize,
    pub text: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct Node {
    pub id: String,
    /// "repo", "folder", "package", "missing", ...
    pub kind: String,
    pub label: String,
    /// Path relative to the scan root.
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub attrs: BTreeMap<String, String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Edge {
    pub from: String,
    pub to: String,
    /// "dependency", ...
    pub kind: String,
    /// Set when the other end could not be found: why it is suspect.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub suspect: Option<String>,
    pub evidence: Vec<Evidence>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub attrs: BTreeMap<String, String>,
}

/// Something the scan saw and deliberately left out of the map.
#[derive(Serialize, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ignored {
    pub path: String,
    pub reason: String,
}

#[derive(Serialize, Default, Debug)]
pub struct Map {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub ignored: Vec<Ignored>,
}

impl Map {
    /// Sort everything so the same input always serializes to the same bytes,
    /// which keeps `git diff` of a saved map readable.
    pub fn sort(&mut self) {
        self.nodes.sort_by(|a, b| a.id.cmp(&b.id));
        for e in &mut self.edges {
            e.evidence.sort();
            e.evidence.dedup();
        }
        self.edges
            .sort_by(|a, b| (&a.from, &a.to, &a.kind).cmp(&(&b.from, &b.to, &b.kind)));
        self.ignored.sort();
    }
}
