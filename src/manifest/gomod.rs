use super::{normalize, Package, Require};
use std::collections::HashMap;
use std::path::Path;

/// `go.mod`: the module path, its `require`s, and local `replace`s.
pub fn read(path: &Path, dir: &Path, text: &str) -> Vec<Package> {
    let mut name = String::new();
    let mut name_line = 1;
    let mut requires: Vec<(String, usize, String)> = Vec::new();
    let mut replaces: HashMap<String, (String, usize, String)> = HashMap::new();
    let mut block: Option<&str> = None;

    for (i, raw) in text.lines().enumerate() {
        let line_no = i + 1;
        let line = raw.split("//").next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (directive, rest) = match block {
            Some(b) if line == ")" => {
                let _ = b;
                block = None;
                continue;
            }
            Some(b) => (b, line),
            None => {
                let (kw, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
                let rest = rest.trim();
                if kw == "module" {
                    name = rest.trim_matches('"').to_string();
                    name_line = line_no;
                    continue;
                }
                if (kw == "require" || kw == "replace") && rest == "(" {
                    block = Some(if kw == "require" { "require" } else { "replace" });
                    continue;
                }
                (kw, rest)
            }
        };
        match directive {
            "require" => {
                if let Some(module) = rest.split_whitespace().next() {
                    requires.push((module.to_string(), line_no, raw.trim().to_string()));
                }
            }
            "replace" => {
                if let Some((left, right)) = rest.split_once("=>") {
                    let from = left.split_whitespace().next().unwrap_or("").to_string();
                    let to = right.split_whitespace().next().unwrap_or("").to_string();
                    if to.starts_with('.') || to.starts_with('/') {
                        replaces.insert(from, (to, line_no, raw.trim().to_string()));
                    }
                }
            }
            _ => {}
        }
    }

    let requires = requires
        .into_iter()
        .map(|(module, line, text)| {
            let mut evidence = vec![(line, text)];
            let local = replaces.get(&module).map(|(to, rline, rtext)| {
                evidence.push((*rline, rtext.clone()));
                normalize(&dir.join(to))
            });
            Require { name: module, path: local, url: None, evidence }
        })
        .collect();

    if name.is_empty() {
        return Vec::new();
    }
    vec![Package {
        ecosystem: "go",
        name,
        aliases: Vec::new(),
        kind: "module".into(),
        dir: dir.to_path_buf(),
        manifest: path.to_path_buf(),
        line: name_line,
        requires,
        test: false,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_requires_and_local_replaces() {
        let text = "module example.com/sdk\n\ngo 1.22\n\nrequire (\n\tgithub.com/a/b v1.0.0 // indirect\n\tgithub.com/c/d v0.0.0\n)\n\nreplace github.com/c/d => ../d\n";
        let pkgs = read(Path::new("/x/go.mod"), Path::new("/x"), text);
        let p = &pkgs[0];
        assert_eq!(p.name, "example.com/sdk");
        assert_eq!(p.requires.len(), 2);
        let d = &p.requires[1];
        assert_eq!(d.name, "github.com/c/d");
        assert_eq!(d.path.as_deref(), Some(Path::new("/d")));
        assert_eq!(d.evidence.iter().map(|e| e.0).collect::<Vec<_>>(), vec![7, 10]);
    }
}
