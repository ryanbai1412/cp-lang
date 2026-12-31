//! The runtime on demand (architecture.md, Size: "runtime helpers only when used"): the
//! runtime's text cut into its top-level items, and only the items the program's own C++ names
//! printed, closed over the names those items use, in the runtime's order. An item that defines
//! no name (an include, a `#if` group, a hook the toolchain calls) is always printed.
use std::collections::{BTreeMap, BTreeSet};

/// The items of `runtime` that `program` reaches, in `runtime`'s order.
pub(crate) fn used(runtime: &str, program: &str) -> String {
    let items = items(runtime);
    let mut by_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, it) in items.iter().enumerate() {
        for &n in &it.defines {
            by_name.entry(n).or_default().push(i);
        }
    }
    let mut keep = vec![false; items.len()];
    let mut todo: Vec<&str> = words(program).into_iter().collect();
    for (i, it) in items.iter().enumerate() {
        if it.defines.is_empty() {
            keep[i] = true;
            todo.extend(words(it.text));
        }
    }
    let mut seen = BTreeSet::new();
    while let Some(n) = todo.pop() {
        if !seen.insert(n) {
            continue;
        }
        for &i in by_name.get(n).into_iter().flatten() {
            if !std::mem::replace(&mut keep[i], true) {
                todo.extend(words(items[i].text));
            }
        }
    }
    (items.iter().zip(keep))
        .filter(|(_, k)| *k)
        .map(|(it, _)| it.text)
        .collect()
}

/// A top-level piece of the runtime, with the comment lines before it, and what it defines.
pub(crate) struct Item<'a> {
    pub text: &'a str,
    pub defines: Vec<&'a str>,
}

/// `text` cut where a line ends at depth 0 outside a `#if` group, after a `;`, a `}` or a
/// preprocessor line; comment lines join the item after them.
pub(crate) fn items(text: &str) -> Vec<Item<'_>> {
    let (mut out, mut start, mut at) = (Vec::new(), 0, 0);
    let (mut depth, mut group) = (0i32, 0i32);
    for line in text.split_inclusive('\n') {
        at += line.len();
        let t = line.trim();
        if let Some(d) = t.strip_prefix('#') {
            let d = d.trim_start();
            if d.starts_with("if") {
                group += 1;
            } else if d.starts_with("endif") {
                group -= 1;
            }
        } else {
            depth += code(line).iter().map(|&(_, c)| brace(c)).sum::<i32>();
        }
        let ends = t.starts_with('#') || t.ends_with(';') || t.ends_with('}');
        if depth == 0 && group == 0 && ends && !t.starts_with("//") {
            out.push(item(&text[start..at]));
            start = at;
        }
    }
    if start < text.len() {
        out.push(item(&text[start..]));
    }
    out
}

fn brace(c: u8) -> i32 {
    i32::from(c == b'{') - i32::from(c == b'}')
}

/// The names an item defines: none for an include or a `#if` group, else the one each of its
/// statements declares.
fn item(text: &str) -> Item<'_> {
    let body: Vec<&str> = (text.lines())
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect();
    let pp = |l: &&str| l.trim_start().starts_with('#');
    let defines = if body.iter().any(|l| pp(l) && !l.contains("#define")) {
        Vec::new()
    } else if let Some(d) = body.iter().find(|l| pp(l)) {
        let rest = d.trim_start().trim_start_matches("#define").trim_start();
        let n = rest.bytes().take_while(|&c| word(c)).count();
        vec![&rest[..n]]
    } else {
        statements(text).filter_map(declared).collect()
    };
    Item { text, defines }
}

/// `text`'s statements: cut after each `;` and each closing `}` at depth 0.
fn statements(text: &str) -> impl Iterator<Item = &str> {
    let (mut cuts, mut depth, mut from) = (Vec::new(), 0, 0);
    for (i, c) in code(text) {
        depth += brace(c);
        if depth == 0 && (c == b';' || c == b'}') {
            cuts.push(&text[from..=i]);
            from = i + 1;
        }
    }
    cuts.into_iter()
}

/// The name a statement declares: a struct's name, else the word before its first `(`, `[`,
/// `=`, `{` or `;` outside an `__attribute__`; none for a statement with no word.
fn declared(stmt: &str) -> Option<&str> {
    let code: Vec<(usize, u8)> = code(stmt);
    let mut ws = Vec::new();
    let (mut i, mut skip) = (0, 0);
    while i < code.len() {
        let (at, c) = code[i];
        if skip == 0 && word(c) && (i == 0 || !word(code[i - 1].1)) {
            let n = stmt[at..].bytes().take_while(|&c| word(c)).count();
            ws.push(&stmt[at..at + n]);
        }
        let opens = (c == b'(' && (ws.last() == Some(&"__attribute__") || skip > 0))
            || (c == b'<' && ws.last() == Some(&"template"));
        if opens {
            skip += 1;
        } else if (c == b')' || c == b'>') && skip > 0 {
            skip -= 1;
        } else if b"([={;".contains(&c) && skip == 0 {
            break;
        }
        i += 1;
    }
    let s = ws
        .iter()
        .position(|w| ["struct", "class", "union"].contains(w));
    match s {
        Some(k) => ws.get(k + 1).copied(),
        None => ws
            .last()
            .copied()
            .filter(|w| !w.as_bytes()[0].is_ascii_digit()),
    }
}

fn word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

/// The words `text` names outside comments and literals.
pub(crate) fn words(text: &str) -> BTreeSet<&str> {
    let code = code(text);
    let mut out = BTreeSet::new();
    for (k, &(at, c)) in code.iter().enumerate() {
        let starts = k == 0 || code[k - 1].0 + 1 != at || !word(code[k - 1].1);
        if word(c) && !c.is_ascii_digit() && starts {
            let n = text[at..].bytes().take_while(|&c| word(c)).count();
            out.insert(&text[at..at + n]);
        }
    }
    out
}

/// `text`'s bytes with their offsets, past comments, string and char literals.
fn code(text: &str) -> Vec<(usize, u8)> {
    let b = text.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                    i += 1;
                }
                i += 2;
            }
            q @ (b'"' | b'\'') if i == 0 || !word(b[i - 1]) || q == b'"' => {
                i += 1;
                while i < b.len() && b[i] != q {
                    i += if b[i] == b'\\' { 2 } else { 1 };
                }
                i += 1;
            }
            c => {
                out.push((i, c));
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpl_ir::run::Limits;

    /// The items are the runtime cut, nothing lost; each one either defines a name or is a
    /// preprocessor piece printed always, so no helper is dropped for a name not read.
    #[test]
    fn the_runtime_cuts_into_named_items() {
        let rt = crate::runtime(&Limits::default());
        let items = items(&rt);
        assert_eq!(items.iter().map(|i| i.text).collect::<String>(), rt);
        for it in &items {
            let pp = it.text.lines().any(|l| l.trim_start().starts_with('#'));
            assert!(pp || !it.defines.is_empty(), "no name: {}", it.text);
            for d in &it.defines {
                assert!(it.text.contains(d) && !d.is_empty(), "{d}: {}", it.text);
            }
        }
    }

    /// A helper the program names comes with what it names; one it does not is left out.
    #[test]
    fn only_what_the_program_names_is_printed() {
        let rt = crate::runtime(&Limits::default());
        let none = used(&rt, "int main() { return 0; }");
        let fail = used(&rt, "int main() { cpl_fail(CPL_OVERFLOW); }");
        assert!(!none.contains("cpl_k_add") && !none.contains("cpl_trap("));
        for n in [
            "cpl_trap(",
            "cpl_faults",
            "cpl_tflush(",
            "#define CPL_OVERFLOW",
        ] {
            assert!(fail.contains(n), "{n}");
        }
        assert!(!fail.contains("CPL_NEGATIVE_POWER") && !fail.contains("cpl_k_add"));
    }
}
