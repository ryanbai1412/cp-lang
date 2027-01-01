//! `forms.toml` (check forms.sync, plan/next/design/ir.md §10): one row per surface form (a
//! `NodeKind`) and IR node (an `EK`, `Stmt` or `Place` variant), with a cell for each column
//! of its kind. A cell names the files that handle the form, the spec rules or cases that
//! define it, `n/a: REASON`, or `gap`; gaps are `forms-gaps` in tests/metrics.toml, which only
//! falls. `xtask arch` fails on a form with no row, a row with no form, a missing cell, a file
//! cell out of step with the code (a listed file that does not mention the form, or a file
//! that does and is not listed), an unknown rule or case; `--fix` adds and drops rows and
//! rewrites file cells from the code, keeping rule, case and `n/a` cells. So a new form's N
//! places are a failing table, not memory.
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub const FORMS: &str = "forms.toml";
const SYNTAX: &str = "crates/cpl-syntax/src";
const IR: &str = "crates/cpl-ir/src/ir.rs";
const IR_ENUMS: [&str; 3] = ["EK", "Stmt", "Place"];
/// Categories whose variants name their node unqualified, as `Type::Fn(f)`; `Decl` is also
/// read as `D`, as `use ast::Decl as D` names it.
const BARE: [&str; 3] = ["Type", "Decl", "Pattern"];
const CASE_DIRS: [&str; 2] = ["spec/conformance", "crates/cpl-driver/tests/programs"];

/// A `[[column]]` or `[[form]]` table: its keys' one-line string values, in file order.
type Table = Vec<(String, String)>;

struct Column {
    name: String,
    /// `syntax` or `ir`: the rows it has a cell in.
    of: String,
    /// `files` (with `dirs`), `rules` or `cases`.
    kind: String,
    dirs: Vec<String>,
    /// Why no row has a cell yet: the column is owed by a later step.
    pending: Option<String>,
    /// The `n/a` reason `--fix` writes where no file mentions the form.
    absent: Option<String>,
}

struct Manifest {
    header: String,
    columns: Vec<(Column, Table)>,
    rows: Vec<Table>,
}

fn get<'a>(t: &'a Table, k: &str) -> Option<&'a str> {
    t.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
}

fn parse(text: &str) -> Result<Manifest, String> {
    let (mut header, mut tables) = (String::new(), Vec::<(String, Table)>::new());
    for (i, line) in text.lines().enumerate() {
        let l = line.trim();
        let err = |m: &str| format!("{FORMS}:{}: {m}", i + 1);
        if tables.is_empty() && (l.is_empty() || l.starts_with('#')) {
            header += &format!("{line}\n");
        } else if l.is_empty() || l.starts_with('#') {
        } else if l == "[[column]]" || l == "[[form]]" {
            tables.push((l.to_string(), Table::new()));
        } else {
            let (k, v) = l
                .split_once('=')
                .ok_or_else(|| err("expected `key = \"value\"`"))?;
            let v = v.trim().strip_prefix('"').and_then(|v| v.strip_suffix('"'));
            let v = v.ok_or_else(|| err("values are one-line strings"))?;
            let t = tables
                .last_mut()
                .ok_or_else(|| err("a key before any table"))?;
            t.1.push((k.trim().to_string(), v.to_string()));
        }
    }
    let mut m = Manifest {
        header: format!("{}\n", header.trim_end()),
        columns: Vec::new(),
        rows: Vec::new(),
    };
    for (kind, t) in tables {
        if kind == "[[form]]" {
            m.rows.push(t);
            continue;
        }
        let name = get(&t, "name").ok_or("a column with no name")?.to_string();
        let words = |k: &str| {
            get(&t, k).map_or(Vec::new(), |v| {
                v.split_whitespace().map(String::from).collect()
            })
        };
        let c = Column {
            of: get(&t, "of").unwrap_or("").to_string(),
            kind: get(&t, "kind").unwrap_or("files").to_string(),
            dirs: words("dirs"),
            pending: get(&t, "pending").map(String::from),
            absent: get(&t, "absent").map(String::from),
            name,
        };
        if !["syntax", "ir"].contains(&c.of.as_str())
            || !["files", "rules", "cases"].contains(&c.kind.as_str())
        {
            return Err(format!(
                "{FORMS}: column {}: `of` is syntax or ir, `kind` files, rules or cases",
                c.name
            ));
        }
        m.columns.push((c, t));
    }
    Ok(m)
}

fn render(m: &Manifest) -> String {
    let mut s = m.header.clone();
    let table = |s: &mut String, head: &str, t: &Table| {
        *s += &format!("\n{head}\n");
        t.iter()
            .for_each(|(k, v)| *s += &format!("{k} = \"{v}\"\n"));
    };
    m.columns
        .iter()
        .for_each(|(_, t)| table(&mut s, "[[column]]", t));
    m.rows.iter().for_each(|t| table(&mut s, "[[form]]", t));
    s
}

/// The variants of `pub enum NAME` in `text`: its lines at four spaces that start a name.
fn variants(text: &str, name: &str) -> Vec<String> {
    let Some(at) = text.find(&format!("pub enum {name}")) else {
        return Vec::new();
    };
    (text[at..].lines().skip(1))
        .take_while(|l| !l.starts_with('}'))
        .filter_map(|l| l.strip_prefix("    "))
        .filter(|l| l.starts_with(|c: char| c.is_ascii_uppercase()))
        .map(|l| {
            l.split(|c: char| !c.is_alphanumeric())
                .next()
                .unwrap_or("")
                .to_string()
        })
        .collect()
}

/// Each form's id with the strings whose mention, as a whole path, says a file handles it.
fn forms(root: &Path) -> Vec<(String, Vec<String>)> {
    let read = |p: &str| std::fs::read_to_string(root.join(p)).unwrap_or_default();
    let ast = sources(root, &[format!("{SYNTAX}/ast.rs"), format!("{SYNTAX}/ast")])
        .into_iter()
        .map(|(_, text)| text)
        .collect::<Vec<_>>()
        .join("\n");
    // `next::Expr::Bin` names a `BinExpr`: each category's variant and the node it holds; and
    // an accessor whose result holds a node reads it.
    let mut cats: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let blocks = (ast.split("category! {").skip(1)).chain(ast.split("pub enum ").skip(1));
    for block in blocks {
        let (head, body) = block.split_once('{').unwrap_or(("", ""));
        let cat = head.split_whitespace().last().unwrap_or("").to_string();
        let body = body.split('}').next().unwrap_or("");
        for l in body.lines().map(str::trim) {
            if let Some((v, node)) = l
                .trim_end_matches(',')
                .strip_suffix(')')
                .and_then(|l| l.split_once('('))
            {
                let n = cats.entry(node.to_string()).or_default();
                n.extend(["next", "ast"].map(|p| format!("{p}::{cat}::{v}")));
                // `Stmt` and `Expr` bare would match the IR's and the typed tree's variants.
                if BARE.contains(&cat.as_str()) {
                    n.push(format!("{cat}::{v}("));
                }
                if cat == "Decl" {
                    n.push(format!("D::{v}("));
                }
            }
        }
    }
    // `.ret()` reads a `RetType`: each accessor and the nodes its result holds.
    for l in ast.lines().map(str::trim) {
        let Some(rest) = l.strip_prefix("pub fn ") else {
            continue;
        };
        let Some((name, ret)) = rest.split_once("(&self) -> ") else {
            continue;
        };
        for node in ret.split(|c: char| !c.is_alphanumeric()) {
            cats.entry(node.to_string())
                .or_default()
                .push(format!(".{name}("));
        }
    }
    let mut out: Vec<(String, Vec<String>)> =
        (variants(&read(&format!("{SYNTAX}/file.rs")), "NodeKind").into_iter())
            .map(|k| {
                let mut n = vec![
                    format!("next::{k}"),
                    format!("ast::{k}"),
                    format!("NodeKind::{k}"),
                    format!("{k}::cast"),
                ];
                n.extend(cats.get(&k).cloned().unwrap_or_default());
                (format!("syntax:{k}"), n)
            })
            .collect();
    let ir = read(IR);
    for e in IR_ENUMS {
        out.extend(
            variants(&ir, e)
                .into_iter()
                .map(|v| (format!("ir:{e}::{v}"), vec![format!("{e}::{v}")])),
        );
    }
    out
}

fn name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Every needle ends in a path component or method name, optionally followed
/// by `(`. Index those names once per file before checking whole paths.
struct Source<'a> {
    text: &'a str,
    names: BTreeSet<&'a str>,
}

impl<'a> Source<'a> {
    fn new(text: &'a str) -> Self {
        let names = text
            .split([':', '.'])
            .skip(1)
            .map(|rest| &rest[..rest.find(|c| !name_char(c)).unwrap_or(rest.len())])
            .filter(|name| !name.is_empty())
            .collect();
        Self { text, names }
    }

    fn mentions(&self, needles: &[String]) -> bool {
        needles.iter().any(|n| {
            let name = n.trim_end_matches('(').rsplit([':', '.']).next().unwrap();
            self.names.contains(name)
                && self.text.match_indices(n.as_str()).any(|(i, _)| {
                    let after = self.text[i + n.len()..].chars().next();
                    let before = self.text[..i].chars().next_back();
                    (n.ends_with('(') || !after.is_some_and(name_char))
                        && !(n.starts_with(|c: char| c.is_ascii_uppercase())
                            && before.is_some_and(name_char))
                })
        })
    }
}

/// Each source file under a column's dirs, by its path from `root`, with its text.
fn sources(root: &Path, dirs: &[String]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = (dirs.iter())
        .flat_map(|d| match root.join(d).is_file() {
            true => vec![root.join(d)],
            false => crate::exit::files(&root.join(d), "rs"),
        })
        .filter(|p| !p.components().any(|c| c.as_os_str() == "tests") && !p.ends_with("tests.rs"))
        .filter_map(|p| {
            let rel = p.strip_prefix(root).ok()?.to_string_lossy().into_owned();
            Some((rel, std::fs::read_to_string(&p).ok()?))
        })
        .collect();
    out.sort();
    out
}

fn is_gap(cell: &str) -> bool {
    cell == "gap"
}

/// `gap` cells: what `forms-gaps` counts.
pub fn gaps(root: &Path) -> u64 {
    let text = std::fs::read_to_string(root.join(FORMS)).unwrap_or_default();
    let Ok(m) = parse(&text) else { return 0 };
    let cols: Vec<&str> = (m.columns.iter())
        .filter(|(c, _)| c.pending.is_none())
        .map(|(c, _)| c.name.as_str())
        .collect();
    (m.rows.iter())
        .flat_map(|r| {
            r.iter()
                .filter(|(k, v)| cols.contains(&k.as_str()) && is_gap(v))
        })
        .count() as u64
}

pub fn check(root: &Path, fix: bool) -> Vec<String> {
    let path = root.join(FORMS);
    let mut m = match parse(&std::fs::read_to_string(&path).unwrap_or_default()) {
        Ok(m) => m,
        Err(e) => return vec![e],
    };
    let found = forms(root);
    let rules: std::collections::BTreeSet<String> =
        (crate::exit::files(&root.join("spec/core"), "md").iter())
            .flat_map(|p| crate::coverage::defined(&std::fs::read_to_string(p).unwrap_or_default()))
            .collect();
    let columns: Vec<Vec<(String, String)>> = (m.columns.iter())
        .map(|(c, _)| {
            if c.kind == "files" && c.pending.is_none() {
                sources(root, &c.dirs)
            } else {
                Vec::new()
            }
        })
        .collect();
    let handled: Vec<Vec<_>> = columns
        .iter()
        .map(|files| {
            files
                .iter()
                .map(|(path, text)| (path.as_str(), Source::new(text)))
                .collect()
        })
        .collect();
    let old: BTreeMap<String, Table> = (m.rows.iter())
        .filter_map(|r| Some((get(r, "id")?.to_string(), r.clone())))
        .collect();
    let mut out = Vec::new();
    let mut next = Vec::new();
    for (id, needles) in &found {
        let of = id.split(':').next().unwrap_or("");
        let had = old.get(id);
        if had.is_none() {
            out.push(format!(
                "{FORMS}: {id} has no row; `cargo xtask arch --fix` adds it"
            ));
        }
        let mut row: Table = vec![("id".into(), id.clone())];
        for ((c, _), files) in m.columns.iter().zip(&handled) {
            if c.of != of || c.pending.is_some() {
                if had.and_then(|h| get(h, &c.name)).is_some() {
                    out.push(format!(
                        "{FORMS}: {id}: column {} takes no cell here",
                        c.name
                    ));
                }
                continue;
            }
            let cell = had.and_then(|h| get(h, &c.name));
            let at = |m: String| format!("{FORMS}: {id}: {}: {m}", c.name);
            let kept = |cell: Option<&str>| match cell {
                Some(v) if v.starts_with("n/a: ") && v.len() > 5 => v.to_string(),
                _ => match &c.absent {
                    Some(a) => format!("n/a: {a}"),
                    None => "gap".into(),
                },
            };
            let value = match c.kind.as_str() {
                "files" => {
                    let mention: Vec<&str> = (files.iter())
                        .filter(|(_, t)| t.mentions(needles))
                        .map(|(p, _)| *p)
                        .collect();
                    let want = if mention.is_empty() {
                        kept(cell)
                    } else {
                        mention.join(" ")
                    };
                    match cell {
                        Some(v) if v == want => {}
                        Some(v) if v.starts_with("n/a") && !mention.is_empty() => {
                            out.push(at(format!("n/a, but {} handle it", mention.join(", "))))
                        }
                        Some(v) if is_gap(v) && !mention.is_empty() => out.push(at(format!(
                            "a gap, but {} handle it; `--fix`",
                            mention.join(", ")
                        ))),
                        Some(v) if !v.starts_with("n/a") && !is_gap(v) => {
                            out.push(at(format!("lists `{v}`; the code says `{want}`; `--fix`")))
                        }
                        Some(_) if mention.is_empty() => {}
                        _ => out.push(at("no cell; `--fix`".into())),
                    }
                    want
                }
                kind => {
                    let v = cell.map_or_else(|| kept(None), String::from);
                    if cell.is_none() {
                        out.push(at("no cell; `--fix`".into()));
                    } else if !v.starts_with("n/a: ") && !is_gap(&v) {
                        for w in v.split_whitespace() {
                            let known = match kind {
                                "rules" => rules.contains(w.trim_start_matches('R')),
                                _ => CASE_DIRS.iter().any(|d| root.join(d).join(w).is_file()),
                            };
                            if !known {
                                out.push(at(format!(
                                    "`{w}` is no {}",
                                    if kind == "rules" { "spec rule" } else { "case" }
                                )));
                            }
                        }
                    }
                    v
                }
            };
            row.push((c.name.clone(), value));
        }
        next.push(row);
    }
    let ids: std::collections::BTreeSet<&str> = found.iter().map(|(id, _)| id.as_str()).collect();
    for id in old.keys().filter(|id| !ids.contains(id.as_str())) {
        out.push(format!("{FORMS}: {id} names no form; `--fix` drops it"));
    }
    if fix {
        m.rows = next;
        let _ = crate::artifact::write(&path, render(&m));
        return Vec::new();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accessors_in_ast_submodules_count_as_reading_their_result() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let forms = forms(root);
        let (_, names) = forms
            .iter()
            .find(|(id, _)| id == "syntax:WherePred")
            .unwrap();
        assert!(Source::new("clause.preds()").mentions(names));
    }

    #[test]
    fn a_mention_is_a_whole_path() {
        let n = |s: &str| vec![s.to_string()];
        assert!(Source::new("x = EK::Int(1)").mentions(&n("EK::Int")));
        assert!(!Source::new("EK::IntoIter").mentions(&n("EK::Int")));
        assert!(!Source::new("TEK::Int").mentions(&n("EK::Int")));
        assert!(Source::new("cpl_syntax::ast::BinExpr").mentions(&n("ast::BinExpr")));
        assert!(Source::new("p::Type::Fn(argument)").mentions(&n("Type::Fn(")));
        assert!(Source::new("node.where_clause()").mentions(&n(".where_clause(")));
        assert!(!Source::new("EK::Intβ").mentions(&n("EK::Int")));
        let text = "pub enum K {\n    /// doc\n    A,\n    B(u8),\n}\npub enum L {\n    C,\n}\n";
        assert_eq!(variants(text, "K"), ["A", "B"]);
    }
}
