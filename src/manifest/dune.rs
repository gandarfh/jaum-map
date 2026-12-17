use super::{Package, Require};
use std::path::Path;

/// A dune `dune` file: every `library` / `executable(s)` stanza is a
/// package; `test(s)` stanzas are returned marked as tests.
pub fn read(path: &Path, dir: &Path, text: &str) -> Vec<Package> {
    let mut out = Vec::new();
    for stanza in parse(text) {
        let Sexp::List(items, line) = &stanza else { continue };
        let Some(Sexp::Atom(head)) = items.first() else { continue };
        let (kind, test) = match head.as_str() {
            "library" => ("library", false),
            "executable" | "executables" => ("executable", false),
            "test" | "tests" => ("test", true),
            _ => continue,
        };

        let mut names: Vec<String> = Vec::new();
        let mut aliases: Vec<String> = Vec::new();
        let mut requires = Vec::new();
        for field in &items[1..] {
            let Sexp::List(f, fline) = field else { continue };
            let Some(Sexp::Atom(key)) = f.first() else { continue };
            let atoms = || f[1..].iter().filter_map(Sexp::atom);
            match key.as_str() {
                "name" | "names" => names.extend(atoms().map(str::to_string)),
                "public_name" | "public_names" => aliases.extend(atoms().map(str::to_string)),
                "libraries" => {
                    let libs: Vec<&str> = f[1..]
                        .iter()
                        .flat_map(|x| match x {
                            Sexp::Atom(a) => vec![a.as_str()],
                            // (re_export lib) counts as depending on lib.
                            Sexp::List(inner, _) => inner.iter().skip(1).filter_map(Sexp::atom).collect(),
                        })
                        .collect();
                    let text = format!("(libraries {})", libs.join(" "));
                    for lib in libs {
                        requires.push(Require {
                            name: lib.to_string(),
                            path: None,
                            url: None,
                            evidence: vec![(*fline, text.clone())],
                        });
                    }
                }
                _ => {}
            }
        }
        // A test stanza is one thing to skip, however many test names it has.
        if test {
            names = vec![names.join(" ")];
        }
        for name in names {
            out.push(Package {
                ecosystem: "dune",
                name,
                aliases: aliases.clone(),
                kind: kind.into(),
                dir: dir.to_path_buf(),
                manifest: path.to_path_buf(),
                line: *line,
                requires: requires.clone(),
                test,
            });
        }
    }
    out
}

/// The S-expressions dune files are written in.
#[derive(Debug, Clone)]
enum Sexp {
    Atom(String),
    List(Vec<Sexp>, usize),
}

impl Sexp {
    fn atom(&self) -> Option<&str> {
        match self {
            Sexp::Atom(a) => Some(a),
            Sexp::List(..) => None,
        }
    }
}

fn parse(text: &str) -> Vec<Sexp> {
    let mut stack: Vec<(Vec<Sexp>, usize)> = vec![(Vec::new(), 1)];
    let mut line = 1;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => line += 1,
            ';' => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        line += 1;
                        break;
                    }
                }
            }
            '(' => stack.push((Vec::new(), line)),
            ')' => {
                if stack.len() > 1 {
                    let (items, start) = stack.pop().unwrap();
                    stack.last_mut().unwrap().0.push(Sexp::List(items, start));
                }
            }
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => {
                            if let Some(n) = chars.next() {
                                s.push(n);
                            }
                        }
                        '\n' => {
                            line += 1;
                            s.push(c);
                        }
                        _ => s.push(c),
                    }
                }
                stack.last_mut().unwrap().0.push(Sexp::Atom(s));
            }
            c if c.is_whitespace() => {}
            c => {
                let mut s = String::from(c);
                while let Some(&n) = chars.peek() {
                    if n.is_whitespace() || n == '(' || n == ')' || n == ';' {
                        break;
                    }
                    s.push(n);
                    chars.next();
                }
                stack.last_mut().unwrap().0.push(Sexp::Atom(s));
            }
        }
    }
    stack.swap_remove(0).0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn library_and_executable_with_their_libraries() {
        let text = "; comment\n(library\n (name tono_lsp_lib)\n (libraries tono_frontend lsp))\n\n(executable\n (name tono_lsp)\n (libraries tono_lsp_lib (re_export yojson)))\n(tests (names a_test) (libraries tono_lsp_lib))\n";
        let pkgs = read(Path::new("/x/dune"), Path::new("/x"), text);
        let names: Vec<_> = pkgs.iter().map(|p| (p.name.as_str(), p.kind.as_str(), p.test)).collect();
        assert_eq!(names, vec![("tono_lsp_lib", "library", false), ("tono_lsp", "executable", false), ("a_test", "test", true)]);
        let libs: Vec<_> = pkgs[1].requires.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(libs, vec!["tono_lsp_lib", "yojson"]);
        assert_eq!(pkgs[0].requires[0].evidence[0].0, 4);
    }
}
