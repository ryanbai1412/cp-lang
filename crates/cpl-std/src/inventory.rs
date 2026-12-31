//! What a contestant arriving from C++, Python, Java, Rust or the AtCoder Library searches for. The
//! left-hand names of `spec/lib/inventory.md` are the one alias table: `lower_bound` finds
//! `first_ge` (handbook/domains/stdlib.md, "Findable without knowing the name").
use std::sync::OnceLock;

/// The table, compiled in so `cpl doc` needs no checkout.
pub const INVENTORY: &str = include_str!("../../../spec/lib/inventory.md");

const LIBS: [&str; 6] = ["C++", "Python", "Java", "Rust", "ACL", "Algorithm"];

/// One operation of the table.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row<'a> {
    /// The 1-based line it is on.
    pub line: usize,
    pub lib: &'a str,
    /// What it is called there, arguments dropped: `lower_bound`, `math.comb`.
    pub from: Vec<String>,
    /// The std names each backticked CP Lang spelling uses: `[["first_ge"]]`, `[["Heap"]]`.
    /// With as many spellings as `from` names, the `i`th spells the `i`th.
    pub spellings: Vec<Vec<String>>,
    /// Which spellings only say what the one before is called on: `Mod` in `pow(a, b)` over
    /// `Mod`.
    pub receiver: Vec<bool>,
}

/// The rows of an inventory table.
pub fn rows(text: &str) -> Vec<Row<'_>> {
    let row = |(n, line): (usize, &str)| {
        let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
        let cells: Vec<&str> = inner.split('|').map(str::trim).collect();
        let [lib, from, to] = cells[..] else {
            return None;
        };
        let gap = |i: usize| to.split('`').nth(2 * i).unwrap_or("").trim();
        let spelt = (code(to).map(named).enumerate()).filter(|(_, n)| !n.is_empty());
        let (receiver, spellings) = spelt
            .map(|(i, n)| (matches!(gap(i), "on" | "over"), n))
            .unzip();
        Some(Row {
            receiver,
            spellings,
            line: n + 1,
            lib: LIBS.into_iter().find(|l| *l == lib)?,
            from: code(from).map(unapplied).collect(),
        })
    };
    text.lines().enumerate().filter_map(row).collect()
}

/// A name another library has for a std item.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Foreign {
    /// `C++`, `Python`, `Java`, `Rust`, `ACL`, or `Algorithm` for a textbook's phrase.
    pub lib: &'static str,
    pub name: String,
}

/// What the table says std's `name` is called elsewhere, in table order, each once.
pub fn foreign(name: &str) -> &'static [Foreign] {
    static BY_NAME: OnceLock<Table> = OnceLock::new();
    found(BY_NAME.get_or_init(|| table(false)), name)
}

/// The names of `foreign(name)` one types meaning `name` itself: those of the rows that spell
/// it, not of a row that only calls something on it, so `lower_bound` is `first_ge` and `pow`
/// is not `Mod`.
pub fn typed(name: &str) -> &'static [Foreign] {
    static BY_NAME: OnceLock<Table> = OnceLock::new();
    found(BY_NAME.get_or_init(|| table(true)), name)
}

type Table = Vec<(String, Vec<Foreign>)>;

fn found<'a>(table: &'a Table, name: &str) -> &'a [Foreign] {
    let found = table.iter().find(|(n, _)| n == name);
    found.map_or(&[], |(_, a)| a)
}

/// Each std name with what the rows that use it call it, or with `spelt`, the rows that spell it.
fn table(spelt: bool) -> Table {
    let mut table: Table = Vec::new();
    for row in rows(INVENTORY) {
        let paired = row.spellings.len() == row.from.len();
        for (i, names) in row.spellings.iter().enumerate() {
            if spelt && row.receiver[i] {
                continue;
            }
            let froms = match paired {
                true => &row.from[i..=i],
                false => &row.from[..],
            };
            for n in names {
                let at = match table.iter().position(|(t, _)| t == n) {
                    Some(at) => at,
                    None => {
                        table.push((n.clone(), Vec::new()));
                        table.len() - 1
                    }
                };
                for f in froms {
                    if f != n && table[at].1.iter().all(|had| had.name != *f) {
                        let (lib, name) = (row.lib, f.clone());
                        table[at].1.push(Foreign { lib, name });
                    }
                }
            }
        }
    }
    table
}

/// The names of `foreign(name)`.
pub fn aliases(name: &str) -> impl Iterator<Item = &'static str> {
    foreign(name).iter().map(|f| f.name.as_str())
}

/// Whether some std module declares `name` at its top level, as `seq` does `rev`: the item a
/// table spelling of that name means, over the members of types that share it (`Monoid.rev`).
pub fn module_level(name: &str) -> bool {
    static NAMES: OnceLock<std::collections::BTreeSet<&'static str>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let decl = |line: &'static str| {
            let mut line = line;
            while let Some(after) = line.strip_prefix('@') {
                line = after.split_once(' ')?.1;
            }
            let rest = line.strip_prefix("pub ")?;
            let rest = ["fn ", "struct ", "enum ", "trait ", "type ", "const "]
                .iter()
                .find_map(|k| rest.strip_prefix(k))?;
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            Some(&rest[..end])
        };
        (crate::TEXTS.iter())
            .flat_map(|(_, text)| text.lines().filter_map(decl))
            .collect()
    });
    names.contains(name)
}

fn code(cell: &str) -> impl Iterator<Item = &str> {
    cell.split('`').skip(1).step_by(2)
}

/// `pow(a, b, m)` -> `pow`, `iter().rev()` -> `iter.rev`.
fn unapplied(span: &str) -> String {
    let mut depth = 0;
    let mut out = String::new();
    for c in span.chars() {
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
        } else if depth == 0 {
            out.push(c);
        }
    }
    out
}

/// The names a spelling uses: a member after `.`, a fn before `(`, or a type. Parameters and
/// operators (`SegTree(op, a, act: f)`, `scan(+)`) are not names.
fn named(span: &str) -> Vec<String> {
    let bytes = span.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut out = Vec::new();
    let mut depth = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            depth += 1;
        } else if bytes[i] == b')' {
            depth -= 1;
        }
        if depth > 0
            || !(bytes[i].is_ascii_alphabetic() || bytes[i] == b'_')
            || (i > 0 && word(bytes[i - 1]))
        {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && word(bytes[i]) {
            i += 1;
        }
        let upper = bytes[start].is_ascii_uppercase();
        let member = start > 0 && bytes[start - 1] == b'.';
        if upper || member || bytes.get(i) == Some(&b'(') {
            out.push(span[start..i].to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_row_names_its_std_spelling() {
        let rows = rows(INVENTORY);
        assert!(rows.len() > 50);
        assert!(
            rows.iter()
                .all(|r| !r.from.is_empty() && !r.spellings.is_empty()),
            "{rows:?}"
        );
        let first = |name| aliases(name).take(2).collect::<Vec<_>>();
        assert_eq!(first("first_ge"), ["lower_bound", "bisect_left"]);
        assert!(aliases("first_ge").any(|a| a == "binary search"));
        assert!(aliases("bsearch").any(|a| a == "partition_point"));
        assert!(aliases("Heap").any(|a| a == "priority_queue"));
        assert_eq!(first("first_gt"), ["upper_bound", "bisect_right"]);
        let lib = |name, alias| Some(foreign(name).iter().find(|f| f.name == alias)?.lib);
        assert_eq!(lib("first_ge", "lower_bound"), Some("C++"));
        assert_eq!(lib("first_ge", "bisect_left"), Some("Python"));
        assert_eq!(lib("List", "ArrayList"), Some("Java"));
        assert_eq!(lib("first_ge", "push_back"), None);
        assert!(aliases("List").any(|a| a == "ArrayList"));
        assert!(aliases("SortedSet").any(|a| a == "TreeSet"));
        assert!(aliases("SortedSet").all(|a| a != "TreeMap"));
        assert!(aliases("HashMap").all(|a| a != "HashMap"));
    }

    #[test]
    fn a_receiver_is_not_typed_as_what_is_called_on_it() {
        let names = |f: &'static [Foreign]| f.iter().map(|f| f.name.as_str()).collect::<Vec<_>>();
        assert!(names(foreign("Mod")).contains(&"pow"));
        assert_eq!(names(typed("Mod")), ["modint"]);
        assert!(names(typed("pow")).contains(&"BigInteger.modPow"));
        assert!(
            names(typed("rev")).contains(&"reverse"),
            "a view is a spelling"
        );
        assert_eq!(names(typed("push"))[..2], ["push_back", "emplace_back"]);
    }

    #[test]
    fn a_name_is_module_level_where_a_module_declares_it() {
        assert!(module_level("rev"), "`@get pub fn rev` in std.seq");
        assert!(module_level("first_ge"));
        assert!(!module_level("max_flow"), "only `FlowGraph.max_flow`");
    }

    #[test]
    fn arguments_and_operators_are_not_names() {
        assert_eq!(named("SegTree(op, a, act: f)"), ["SegTree"]);
        assert_eq!(named("a.scan(+)"), ["scan"]);
        assert_eq!(named("x.inv"), ["inv"]);
        assert_eq!(unapplied("iter().rev()"), "iter.rev");
    }
}
