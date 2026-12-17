mod discover;
mod git;
mod manifest;
mod model;
mod scan;

use model::Map;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "usage: jaum-map scan <folder> [--out <map.json>]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some("scan"), Some(folder)) = (args.first().map(String::as_str), args.get(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let out = match args.get(2).map(String::as_str) {
        Some("--out") => match args.get(3) {
            Some(path) => Some(PathBuf::from(path)),
            None => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        },
        Some(_) => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
        None => None,
    };

    let map = scan::scan(&PathBuf::from(folder));
    print_summary(&map);
    if let Some(out) = out {
        let json = serde_json::to_string_pretty(&map).expect("map serializes");
        if let Err(e) = std::fs::write(&out, json + "\n") {
            eprintln!("could not write {}: {e}", out.display());
            return ExitCode::FAILURE;
        }
        println!("\nwrote {}", out.display());
    }
    ExitCode::SUCCESS
}

fn print_summary(map: &Map) {
    let count = |kind: &str| map.nodes.iter().filter(|n| n.kind == kind).count();
    let suspects = map.edges.iter().filter(|e| e.suspect.is_some()).count();
    println!(
        "{} repos, {} folders, {} packages, {} internal dependencies, {} suspects, {} ignored",
        count("repo"),
        count("folder"),
        count("package"),
        map.edges.len() - suspects,
        suspects,
        map.ignored.len()
    );

    let label: BTreeMap<&str, String> = map
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), format!("{} ({})", n.label, n.path)))
        .collect();

    for container in map.nodes.iter().filter(|n| n.kind == "repo" || n.kind == "folder") {
        let remote = container.attrs.get("remote").map(|r| format!("  {r}")).unwrap_or_default();
        println!("\n{} {}{remote}", container.kind, container.path);
        for p in map.nodes.iter().filter(|n| n.parent.as_deref() == Some(container.id.as_str())) {
            println!("  {:7} {:28} {}", p.attrs["ecosystem"], p.label, p.path);
        }
    }

    println!("\ndependencies");
    for e in map.edges.iter().filter(|e| e.suspect.is_none()) {
        let at = e.evidence.first().map(|ev| format!("{}:{}", ev.file, ev.line)).unwrap_or_default();
        println!("  {} -> {}   {at}", label[e.from.as_str()], label[e.to.as_str()]);
    }
    println!("\nsuspects");
    for e in map.edges.iter().filter(|e| e.suspect.is_some()) {
        let at: Vec<String> = e.evidence.iter().map(|ev| format!("{}:{}", ev.file, ev.line)).collect();
        println!("  {} -> {}", label[e.from.as_str()], label[e.to.as_str()]);
        println!("      {}   [{}]", e.suspect.as_deref().unwrap_or_default(), at.join(", "));
    }

    let mut reasons: BTreeMap<String, usize> = BTreeMap::new();
    for i in &map.ignored {
        let key = if i.reason.starts_with("git worktree") { "git worktrees".to_string() } else { i.reason.clone() };
        *reasons.entry(key).or_default() += 1;
    }
    println!("\nignored");
    for (reason, n) in reasons {
        println!("  {n:3}  {reason}");
    }
}
