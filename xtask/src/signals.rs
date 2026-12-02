//! `cargo xtask signals [KIND]`: everything an agent can ask the debugging tools, as JSON lines
//! read from the registries themselves (plan/next/design/signals.md 1a, item 8): commands, log
//! topics, event kinds, queries, IR stages, `cpl-next` flags and output schemas.
use std::path::{Path, PathBuf};

const KINDS: [&str; 7] = [
    "command", "topic", "event", "query", "stage", "flag", "schema",
];

pub fn main(root: &Path, args: &[String]) -> bool {
    let only = args.first().map(String::as_str);
    if let Some(k) = only.filter(|k| !KINDS.contains(k)) {
        eprintln!("signals: unknown kind {k}; kinds: {}", KINDS.join(", "));
        std::process::exit(2);
    }
    let rows: Vec<String> = records(root)
        .into_iter()
        .filter(|(kind, _)| only.is_none_or(|k| k == *kind))
        .map(|(kind, fields)| {
            let body: String = fields
                .iter()
                .map(|(k, v)| format!(",{}:{}", quote(k), quote(v)))
                .collect();
            format!(
                "{{\"schema\":\"cpl-signals/1\",\"kind\":{}{body}}}",
                quote(kind)
            )
        })
        .collect();
    for r in &rows {
        println!("{r}");
    }
    println!(
        "{{\"schema\":\"cpl-end/1\",\"records\":{},\"dropped\":0}}",
        rows.len()
    );
    true
}

type Record = (&'static str, Vec<(&'static str, String)>);

fn records(root: &Path) -> Vec<Record> {
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    let mut out = Vec::new();
    out.extend(commands(&read("xtask/src/main.rs")));
    out.extend(topics(&read("crates/cpl-next-base/src/log.rs")));
    let mut sources = Vec::new();
    walk(&root.join("crates"), &mut sources);
    sources.sort();
    let mut events = Vec::new();
    let mut queries = Vec::new();
    for f in &sources {
        let rel = f.strip_prefix(root).unwrap_or(f).display().to_string();
        let code = std::fs::read_to_string(f).unwrap_or_default();
        let code = code.split("#[cfg(test)]").next().unwrap_or("");
        events.extend(event_kinds(&rel, code));
        queries.extend(query_names(&rel, code));
    }
    out.extend(events);
    out.extend(queries);
    out.extend(causes(&read("crates/cpl-cases/src/triage.rs")));
    let cmd = read("crates/cpl-cases-bin/src/bin/cpl-next/cmd.rs");
    out.extend(stages(&cmd));
    out.extend(flags(&cmd));
    let mut schemas: Vec<String> = sources
        .iter()
        .chain([root.join("xtask/src/signals.rs")].iter())
        .flat_map(|f| schema_names(&std::fs::read_to_string(f).unwrap_or_default()))
        .collect();
    schemas.sort();
    schemas.dedup();
    out.extend(schemas.into_iter().map(|s| ("schema", vec![("name", s)])));
    out
}

/// Every `.rs` file under `dir`, test files left out.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if p.is_dir() && !matches!(name, "tests" | "target") {
            walk(&p, out);
        } else if name.ends_with(".rs") && name != "tests.rs" {
            out.push(p);
        }
    }
}

fn commands(main: &str) -> Vec<Record> {
    (main.lines())
        .filter_map(|l| l.trim().strip_prefix("Some(\"")?.split_once("\") =>"))
        .map(|(name, _)| ("command", vec![("name", name.to_string())]))
        .collect()
}

/// The topic table's rows: `Query = "query", "what it covers";`.
fn topics(log: &str) -> Vec<Record> {
    (log.lines())
        .filter_map(|l| {
            let (_, rest) = l.trim().split_once(" = \"")?;
            let (name, about) = rest.split_once("\", \"")?;
            let about = about.strip_suffix("\";")?;
            Some((
                "topic",
                vec![("name", name.to_string()), ("about", about.to_string())],
            ))
        })
        .collect()
}

/// Each `ev!(log, Topic, Level, "what", ..)` with its origin; a kind that isn't a literal is
/// left out.
fn event_kinds(file: &str, code: &str) -> Vec<Record> {
    let mut out = Vec::new();
    for (at, _) in code.match_indices("ev!(") {
        if code[..at].ends_with("macro_rules! ") || code[..at].ends_with('`') {
            continue;
        }
        let line = code[..at].matches('\n').count() + 1;
        let args: String = code[at + 4..].chars().take(400).collect();
        let parts: Vec<&str> = args.splitn(5, ',').map(str::trim).collect();
        let [_, topic, level, what, ..] = parts[..] else {
            continue;
        };
        let Some(what) = what.strip_prefix('"').and_then(|w| w.split('"').next()) else {
            continue;
        };
        let what = what.to_string();
        let topic = topic.to_lowercase();
        let level = level.trim_end_matches(')').to_lowercase();
        let origin = format!("{file}:{line}");
        out.push((
            "event",
            vec![
                ("topic", topic.clone()),
                ("level", level),
                ("what", format!("{topic}.{what}")),
                ("origin", origin),
            ],
        ));
    }
    out
}

fn query_names(file: &str, code: &str) -> Vec<Record> {
    let lines: Vec<&str> = code.lines().collect();
    (lines.iter().enumerate())
        .filter_map(|(i, l)| {
            let name = l
                .trim()
                .strip_prefix("const NAME: &'static str = \"")?
                .strip_suffix("\";")?;
            let stage = (lines.get(i + 1))
                .and_then(|n| n.trim().strip_prefix("const STAGE: Topic = Topic::"))
                .and_then(|n| n.strip_suffix(';'))
                .unwrap_or("?");
            Some((
                "query",
                vec![
                    ("name", name.to_string()),
                    ("stage", stage.to_lowercase()),
                    ("origin", format!("{file}:{}", i + 1)),
                ],
            ))
        })
        .collect()
}

/// Each triage cause (`cargo xtask cases --diff`), from its `id:` line in the registry.
fn causes(code: &str) -> Vec<Record> {
    let code = code.split("#[cfg(test)]").next().unwrap_or("");
    (code.lines().enumerate())
        .filter_map(|(i, l)| {
            let id = l.trim().strip_prefix("id: \"")?.strip_suffix("\",")?;
            Some((
                "cause",
                vec![
                    ("id", id.to_string()),
                    (
                        "origin",
                        format!("crates/cpl-cases/src/triage.rs:{}", i + 1),
                    ),
                ],
            ))
        })
        .collect()
}

/// `dump-ir`'s stages, from its usage line: `--stage raw|owned|..`.
fn stages(cmd: &str) -> Vec<Record> {
    let Some((_, rest)) = cmd.split_once("--stage raw") else {
        return Vec::new();
    };
    let list: String = rest
        .chars()
        .take_while(|c| c.is_ascii_lowercase() || *c == '|')
        .collect();
    std::iter::once("raw")
        .chain(list.split('|').filter(|s| !s.is_empty()))
        .map(|s| ("stage", vec![("name", s.to_string())]))
        .collect()
}

/// The flags `cpl-next` takes: its `FLAGS` table.
fn flags(cmd: &str) -> Vec<Record> {
    let Some((_, rest)) = cmd.split_once("const FLAGS") else {
        return Vec::new();
    };
    let table = rest.split("];").next().unwrap_or("");
    (table.lines())
        .filter_map(|l| l.trim().strip_prefix('"')?.strip_suffix("\","))
        .map(|f| {
            (
                "flag",
                vec![("tool", "cpl-next".to_string()), ("name", f.to_string())],
            )
        })
        .collect()
}

/// The versioned output formats `code` writes: `cpl-NAME/N`.
fn schema_names(code: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (at, _) in code.match_indices("cpl-") {
        let rest = &code[at + 4..];
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_lowercase())
            .collect();
        let tail = &rest[name.len()..];
        let Some(v) = tail.strip_prefix('/') else {
            continue;
        };
        let n: String = v.chars().take_while(char::is_ascii_digit).collect();
        if !name.is_empty() && !n.is_empty() {
            out.push(format!("cpl-{name}/{n}"));
        }
    }
    out
}

fn quote(s: &str) -> String {
    let mut q = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => q.push_str("\\\""),
            '\\' => q.push_str("\\\\"),
            c if (c as u32) < 0x20 => q.push_str(&format!("\\u{:04x}", c as u32)),
            c => q.push(c),
        }
    }
    q + "\""
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_are_read_with_their_topic_level_and_origin() {
        let code = "fn f() {\n    cpl_next_base::ev!(\n        log,\n        Link,\n        Debug,\n        \"instance\",\n        k = 1\n    );\n}\n";
        let e = event_kinds("a.rs", code);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].1[2], ("what", "link.instance".to_string()));
        assert_eq!(e[0].1[3], ("origin", "a.rs:2".to_string()));
    }

    #[test]
    fn stages_flags_and_schemas_come_from_their_tables() {
        let cmd = "usage: cpl-next dump-ir --stage raw|owned|canonical FILE\nconst FLAGS: [&str; 2] = [\n    \"--log\",\n    \"--text\",\n];";
        assert_eq!(stages(cmd).len(), 3);
        assert_eq!(flags(cmd).len(), 2);
        assert_eq!(schema_names("\"cpl-log/1\" cpl-next x"), ["cpl-log/1"]);
    }
}
