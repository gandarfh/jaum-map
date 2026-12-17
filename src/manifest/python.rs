use super::{line_of, normalize, Package, Require};
use std::path::Path;
use toml::{Table, Value};

/// `pyproject.toml`: PEP 621 `[project]`, or Poetry's `[tool.poetry]`.
pub fn read(path: &Path, dir: &Path, text: &str) -> Vec<Package> {
    let Ok(doc) = text.parse::<Table>() else {
        return Vec::new();
    };
    let project = doc.get("project").and_then(Value::as_table);
    let poetry = doc
        .get("tool")
        .and_then(Value::as_table)
        .and_then(|t| t.get("poetry"))
        .and_then(Value::as_table);
    let name = project
        .or(poetry)
        .and_then(|t| t.get("name"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();

    let mut requires = Vec::new();
    let mut push = |dep: String, local: Option<std::path::PathBuf>| {
        let evidence = line_of(text, |l| l.contains(&dep));
        requires.push(Require { name: dep, path: local, url: None, evidence: vec![evidence] });
    };
    if let Some(deps) = project.and_then(|p| p.get("dependencies")).and_then(Value::as_array) {
        for spec in deps.iter().filter_map(Value::as_str) {
            let dep: String = spec
                .chars()
                .take_while(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
                .collect();
            push(dep, None);
        }
    }
    if let Some(deps) = poetry.and_then(|p| p.get("dependencies")).and_then(Value::as_table) {
        for (dep, spec) in deps {
            if dep == "python" {
                continue;
            }
            let local = spec
                .as_table()
                .and_then(|t| t.get("path"))
                .and_then(Value::as_str)
                .map(|p| normalize(&dir.join(p)));
            push(dep.clone(), local);
        }
    }

    let line = line_of(text, |l| l.trim_start().starts_with("name")).0;
    vec![Package {
        ecosystem: "python",
        name,
        aliases: Vec::new(),
        kind: "package".into(),
        dir: dir.to_path_buf(),
        manifest: path.to_path_buf(),
        line,
        requires,
        test: false,
    }]
}
