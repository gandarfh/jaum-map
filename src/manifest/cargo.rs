use super::{line_of, normalize, Package, Require};
use std::path::Path;
use toml::{Table, Value};

/// `Cargo.toml`. A workspace-only manifest (no `[package]`) is not a package.
/// `[dev-dependencies]` are left out: they only serve tests.
pub fn read(path: &Path, dir: &Path, text: &str) -> Vec<Package> {
    let Ok(doc) = text.parse::<Table>() else {
        return Vec::new();
    };
    let Some(pkg) = doc.get("package").and_then(Value::as_table) else {
        return Vec::new();
    };
    let name = pkg.get("name").and_then(Value::as_str).unwrap_or_default().to_string();

    let lib = doc.get("lib").and_then(Value::as_table);
    let aliases = lib
        .and_then(|l| l.get("name"))
        .and_then(Value::as_str)
        .map(|n| vec![n.to_string()])
        .unwrap_or_default();
    let kind = if lib.is_some() || dir.join("src/lib.rs").exists() { "library" } else { "binary" };

    fn dep_tables(t: &Table) -> impl Iterator<Item = &Table> {
        ["dependencies", "build-dependencies"]
            .into_iter()
            .filter_map(|key| t.get(key).and_then(Value::as_table))
    }
    let mut tables: Vec<&Table> = dep_tables(&doc).collect();
    if let Some(targets) = doc.get("target").and_then(Value::as_table) {
        for t in targets.values().filter_map(Value::as_table) {
            tables.extend(dep_tables(t));
        }
    }

    let mut requires = Vec::new();
    for deps in tables {
        for (key, value) in deps {
            let (real, local, url) = match value {
                Value::String(_) => (key.clone(), None, None),
                Value::Table(t) => (
                    t.get("package").and_then(Value::as_str).unwrap_or(key).to_string(),
                    t.get("path").and_then(Value::as_str).map(|p| normalize(&dir.join(p))),
                    t.get("git").and_then(Value::as_str).map(str::to_string),
                ),
                _ => continue,
            };
            let evidence = line_of(text, |l| {
                let l = l.trim_start();
                l.strip_prefix(key.as_str())
                    .is_some_and(|rest| rest.trim_start().starts_with('=') || rest.starts_with('.'))
                    || l.ends_with(&format!("dependencies.{key}]"))
            });
            requires.push(Require { name: real, path: local, url, evidence: vec![evidence] });
        }
    }

    let line = line_of(text, |l| l.trim_start().starts_with("name")).0;
    vec![Package {
        ecosystem: "cargo",
        name,
        aliases,
        kind: kind.into(),
        dir: dir.to_path_buf(),
        manifest: path.to_path_buf(),
        line,
        requires,
        test: false,
    }]
}
