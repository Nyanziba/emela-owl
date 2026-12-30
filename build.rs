//! Embed the same examples exercised by the integration tests. The installed
//! CLI has no runtime dependency on a checkout or documentation server.
use std::{collections::BTreeMap, env, fs, path::Path};

type Rows = BTreeMap<(String, &'static str), (String, usize, String)>;

fn snippet(text: &str, i: usize, id: &str) -> String {
    let lines: Vec<_> = text.lines().collect();
    let start = lines[..i]
        .iter()
        .rposition(|s| s.trim().is_empty())
        .map_or(0, |n| n + 1);
    let start = if matches!(
        id,
        "EL103" | "EL104" | "EL203" | "EL204" | "EL205" | "EL602" | "EL606"
    ) && start > 1
    {
        lines[..start - 1]
            .iter()
            .rposition(|s| s.trim().is_empty())
            .map_or(0, |n| n + 1)
    } else {
        start
    };
    let end = lines[i..]
        .iter()
        .position(|s| s.trim().is_empty())
        .map_or(lines.len(), |n| n + i);
    lines[start.max(i.saturating_sub(16))..end.min(i + 17)]
        .iter()
        .map(|s| {
            s.split("# expect ")
                .next()
                .unwrap_or(s)
                .split("# keep ")
                .next()
                .unwrap_or(s)
                .trim_end()
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim_end()
        .to_owned()
}
fn visit(dir: &Path, examples: &mut Rows) {
    let mut files = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect::<Vec<_>>();
    files.sort();
    for file in files {
        if file.is_symlink() {
            continue;
        }
        if file.is_dir() {
            if !file.ends_with("target")
                && !file.ends_with(".git")
                && !file.ends_with(if env::var_os("CARGO_FEATURE_EMELA_0_29").is_some() {
                    "next"
                } else {
                    "v029"
                })
            {
                visit(&file, examples);
            }
            continue;
        }
        if !matches!(
            file.extension().and_then(|p| p.to_str()),
            Some("emel" | "emelx" | "toml" | "txt")
        ) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        for (i, line) in text.lines().enumerate() {
            for (marker, kind) in [("# expect ", "example"), ("# keep ", "counterexample")] {
                let Some((_, items)) = line.split_once(marker) else {
                    continue;
                };
                for id in items
                    .split_whitespace()
                    .filter(|s| s.len() == 5 && s.starts_with("EL"))
                {
                    let key = (id.to_owned(), kind);
                    let example = (
                        file.to_string_lossy().replace('\\', "/"),
                        i + 1,
                        snippet(&text, i, id),
                    );
                    if !example.2.is_empty() {
                        examples.entry(key).or_insert(example);
                    }
                }
            }
        }
    }
}
fn main() {
    println!("cargo:rerun-if-changed=cases");
    let mut rows = BTreeMap::new();
    visit(Path::new("cases"), &mut rows);
    let mut src = String::from("&[\n");
    for ((id, kind), (file, line, code)) in rows {
        src.push_str(&format!("({id:?},{kind:?},{file:?},{line},{code:?}),\n"));
    }
    src.push_str("]\n");
    fs::write(
        Path::new(&env::var_os("OUT_DIR").unwrap()).join("examples.rs"),
        src,
    )
    .unwrap();
}
