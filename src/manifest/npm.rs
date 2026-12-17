use super::{line_of, normalize, Package, Require};
use serde_json::Value;
use std::path::Path;

/// `package.json`. `devDependencies` are left out: tooling and tests.
pub fn read(path: &Path, dir: &Path, text: &str) -> Vec<Package> {
    let Ok(doc) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let name = doc.get("name").and_then(Value::as_str).map(str::to_string).unwrap_or_default();

    let mut requires = Vec::new();
    for key in ["dependencies", "peerDependencies", "optionalDependencies"] {
        let Some(deps) = doc.get(key).and_then(Value::as_object) else { continue };
        for (dep, spec) in deps {
            let spec = spec.as_str().unwrap_or_default();
            let local = ["file:", "link:"]
                .iter()
                .find_map(|p| spec.strip_prefix(p))
                .map(|p| normalize(&dir.join(p)));
            let quoted = format!("\"{dep}\"");
            let evidence = line_of(text, |l| l.trim_start().starts_with(&quoted));
            requires.push(Require { name: dep.clone(), path: local, url: None, evidence: vec![evidence] });
        }
    }

    let line = line_of(text, |l| l.trim_start().starts_with("\"name\"")).0;
    vec![Package {
        ecosystem: "npm",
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
