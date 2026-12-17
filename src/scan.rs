//! Step 1c: place every package in its repo (or plain folder) and link
//! packages to each other through what their manifests ask for. A request
//! that points inside the scanned folder but finds nothing there becomes a
//! suspect edge instead of being dropped.

use crate::discover::discover;
use crate::git;
use crate::manifest::{self, normalize, Package, Require};
use crate::model::{Edge, Evidence, Ignored, Map, Node};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Directory names that, by convention in the ecosystems read here, hold
/// tests or test data. A package under one of them is a test, not
/// implementation. Project-specific test folders come from project rules.
const TEST_DIRS: &[&str] = &["test", "tests", "testdata", "__tests__", "fixtures"];

struct Repo {
    dir: PathBuf,
    id: String,
    remote: Option<String>,
}

enum Resolved {
    Internal(usize),
    Missing { path: String, label: String, reason: String },
    External,
}

pub fn scan(root: &Path) -> Map {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let rel = |p: &Path| -> String {
        match p.strip_prefix(&root) {
            Ok(r) if r.as_os_str().is_empty() => ".".into(),
            Ok(r) => r.display().to_string(),
            Err(_) => p.display().to_string(),
        }
    };

    let found = discover(&root);
    let mut map = Map::default();

    // Containers: git repos, deepest first so nested repos win.
    let mut repos: Vec<Repo> = found
        .repos
        .iter()
        .map(|dir| Repo {
            dir: dir.clone(),
            id: format!("repo:{}", rel(dir)),
            remote: git::origin_url(dir).map(|u| git::normalize_url(&u)),
        })
        .collect();
    repos.sort_by_key(|r| std::cmp::Reverse(r.dir.components().count()));

    let container_of = |dir: &Path| -> (String, PathBuf) {
        if let Some(r) = repos.iter().find(|r| dir.starts_with(&r.dir)) {
            return (r.id.clone(), r.dir.clone());
        }
        let first = dir.strip_prefix(&root).ok().and_then(|r| r.components().next());
        match first {
            Some(c) => (format!("folder:{}", c.as_os_str().to_string_lossy()), root.join(c)),
            None => ("folder:.".into(), root.clone()),
        }
    };

    for (path, owner) in &found.worktrees {
        map.ignored.push(Ignored { path: rel(path), reason: format!("git worktree of {}", rel(Path::new(owner))) });
    }

    // Packages, minus tests.
    let mut packages: Vec<(Package, String)> = Vec::new();
    let mut folders: BTreeMap<String, PathBuf> = BTreeMap::new();
    for manifest_path in &found.manifests {
        for pkg in manifest::read(manifest_path) {
            let (container, container_dir) = container_of(&pkg.dir);
            let where_ = format!("{}#{}", rel(manifest_path), pkg.name);
            if pkg.test {
                map.ignored.push(Ignored { path: where_, reason: format!("test ({} {} stanza)", pkg.ecosystem, pkg.kind) });
                continue;
            }
            let inside = pkg.dir.strip_prefix(&container_dir).unwrap_or(&pkg.dir);
            if let Some(t) = inside.components().find(|c| TEST_DIRS.iter().any(|t| c.as_os_str() == *t)) {
                map.ignored.push(Ignored { path: where_, reason: format!("under a `{}` directory", t.as_os_str().to_string_lossy()) });
                continue;
            }
            if container.starts_with("folder:") {
                folders.insert(container.clone(), container_dir);
            }
            packages.push((pkg, container));
        }
    }

    // Ids, and the two indexes linking uses.
    let mut ids: Vec<String> = Vec::new();
    for (p, _) in &packages {
        let mut id = format!("{}:{}", p.ecosystem, rel(&p.dir));
        if p.ecosystem == "dune" || ids.contains(&id) {
            id = format!("{id}#{}", p.name);
        }
        ids.push(id);
    }
    let mut by_name: HashMap<(&str, String), Vec<usize>> = HashMap::new();
    let mut by_dir: HashMap<(&str, PathBuf), Vec<usize>> = HashMap::new();
    for (i, (p, _)) in packages.iter().enumerate() {
        // An executable can be run, not depended on: dune lets one share a
        // name with the library it wraps, and `(libraries x)` means the library.
        if p.kind == "executable" {
            by_dir.entry((p.ecosystem, p.dir.clone())).or_default().push(i);
            continue;
        }
        for n in std::iter::once(&p.name).chain(&p.aliases) {
            by_name.entry((p.ecosystem, name_key(p.ecosystem, n))).or_default().push(i);
        }
        by_dir.entry((p.ecosystem, p.dir.clone())).or_default().push(i);
    }

    let resolve = |p: &Package, r: &Require| -> Resolved {
        if let Some(path) = &r.path {
            if let Some(js) = by_dir.get(&(p.ecosystem, path.clone())) {
                return Resolved::Internal(js[0]);
            }
            let reason = if path.exists() {
                format!("{} has no {} manifest", rel(path), p.ecosystem)
            } else {
                format!("{} does not exist", rel(path))
            };
            return Resolved::Missing { path: rel(path), label: r.name.clone(), reason };
        }
        if let Some(url) = &r.url {
            let url = git::normalize_url(url);
            let Some(repo) = repos.iter().find(|c| c.remote.as_deref() == Some(url.as_str())) else {
                return Resolved::External;
            };
            let hit = by_name
                .get(&(p.ecosystem, name_key(p.ecosystem, &r.name)))
                .and_then(|js| js.iter().find(|&&j| packages[j].0.dir.starts_with(&repo.dir)));
            return match hit {
                Some(&j) => Resolved::Internal(j),
                None => Resolved::Missing {
                    path: rel(&repo.dir),
                    label: r.name.clone(),
                    reason: format!("{} has no package named {}", rel(&repo.dir), r.name),
                },
            };
        }
        if let Some(js) = by_name.get(&(p.ecosystem, name_key(p.ecosystem, &r.name))) {
            return Resolved::Internal(js[0]);
        }
        if p.ecosystem == "go" {
            // A module path under a scanned repo's remote names a directory in it.
            let module = r.name.to_lowercase();
            for repo in &repos {
                let Some(remote) = &repo.remote else { continue };
                let sub = if module == *remote { Some("") } else { module.strip_prefix(&format!("{remote}/")) };
                let Some(sub) = sub else { continue };
                let dir = normalize(&repo.dir.join(sub));
                if let Some(js) = by_dir.get(&("go", dir.clone())) {
                    return Resolved::Internal(js[0]);
                }
                let what = if dir.exists() { "has no go.mod" } else { "does not exist" };
                return Resolved::Missing {
                    path: rel(&dir),
                    label: r.name.clone(),
                    reason: format!("module path points into {}, but {} {what}", rel(&repo.dir), rel(&dir)),
                };
            }
        }
        Resolved::External
    };

    // Nodes.
    for repo in &repos {
        let mut attrs = BTreeMap::new();
        if let Some(remote) = &repo.remote {
            attrs.insert("remote".into(), remote.clone());
        }
        map.nodes.push(Node {
            id: repo.id.clone(),
            kind: "repo".into(),
            label: label_of(&repo.dir),
            path: rel(&repo.dir),
            parent: None,
            attrs,
        });
    }
    for (id, dir) in &folders {
        map.nodes.push(Node { id: id.clone(), kind: "folder".into(), label: label_of(dir), path: rel(dir), parent: None, attrs: BTreeMap::new() });
    }
    for (i, (p, container)) in packages.iter().enumerate() {
        let mut attrs = BTreeMap::new();
        attrs.insert("ecosystem".into(), p.ecosystem.to_string());
        attrs.insert("kind".into(), p.kind.clone());
        attrs.insert("manifest".into(), format!("{}:{}", rel(&p.manifest), p.line));
        if !p.aliases.is_empty() {
            attrs.insert("aliases".into(), p.aliases.join(", "));
        }
        map.nodes.push(Node {
            id: ids[i].clone(),
            kind: "package".into(),
            label: if p.name.is_empty() { label_of(&p.dir) } else { p.name.clone() },
            path: rel(&p.dir),
            parent: Some(container.clone()),
            attrs,
        });
    }

    // Edges.
    let mut edges: BTreeMap<(String, String), Edge> = BTreeMap::new();
    let mut missing: BTreeMap<String, Node> = BTreeMap::new();
    for (i, (p, _)) in packages.iter().enumerate() {
        for r in &p.requires {
            let (to, suspect) = match resolve(p, r) {
                Resolved::Internal(j) if j != i => (ids[j].clone(), None),
                Resolved::Missing { path, label, reason } => {
                    let id = format!("missing:{path}");
                    missing.entry(id.clone()).or_insert_with(|| Node {
                        id: id.clone(),
                        kind: "missing".into(),
                        label,
                        path,
                        parent: None,
                        attrs: BTreeMap::new(),
                    });
                    (id, Some(reason))
                }
                _ => continue,
            };
            let evidence = r.evidence.iter().map(|(line, text)| Evidence { file: rel(&p.manifest), line: *line, text: text.clone() });
            let edge = edges.entry((ids[i].clone(), to.clone())).or_insert_with(|| Edge {
                from: ids[i].clone(),
                to,
                kind: "dependency".into(),
                suspect: suspect.clone(),
                evidence: Vec::new(),
                attrs: BTreeMap::from([("ecosystem".into(), p.ecosystem.to_string())]),
            });
            edge.evidence.extend(evidence);
        }
    }
    map.nodes.extend(missing.into_values());
    map.edges = edges.into_values().collect();
    map.sort();
    map
}

/// How names compare within an ecosystem: Cargo treats `-` and `_` alike,
/// Python also ignores case and `.`.
fn name_key(ecosystem: &str, name: &str) -> String {
    match ecosystem {
        "cargo" => name.replace('-', "_"),
        "python" => name.to_lowercase().replace(['_', '.'], "-"),
        _ => name.to_string(),
    }
}

fn label_of(dir: &Path) -> String {
    dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| ".".into())
}
