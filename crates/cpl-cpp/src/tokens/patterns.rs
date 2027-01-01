//! Print repeated definitions with a function-like macro. Expansion must give
//! exactly the tokens we started with, including each instance's own name.
use super::{c, joined, print, Spelling, Style, Tok, C, COMPACT_WIDTH};
use std::collections::BTreeMap;

/// A single-token type can occupy the same position as an aggregate name.
/// Typed integers stay whole and expand without commas. Never take an
/// argument from inside a literal or directive.
fn fixed(t: &Tok) -> Option<&Tok> {
    match t {
        Tok::Name(_) => None,
        Tok::Word(w)
            if matches!(
                w.as_str(),
                "int64_t" | "uint64_t" | "uint8_t" | "__int128" | "double" | "bool" | "cpl_unit"
            ) =>
        {
            None
        }
        Tok::Word(w) if w.starts_with(|c: char| c.is_ascii_digit()) => None,
        Tok::Word(_) | Tok::Punct(_) | Tok::Lit(_) | Tok::Pre(_) | Tok::Nl | Tok::Comment(_) => {
            Some(t)
        }
    }
}

/// Each type, helper and function is a separate part. Directives must
/// remain at the beginning of their own lines outside any replacement list.
fn groups(parts: &[&mut C]) -> Vec<Vec<usize>> {
    let mut groups = BTreeMap::new();
    for (i, part) in parts.iter().enumerate() {
        let body = &part.0;
        if body.is_empty() || body.iter().any(|t| matches!(t, Tok::Pre(_))) {
            continue;
        }
        let key: Vec<_> = body.iter().map(fixed).collect();
        groups.entry(key).or_insert_with(Vec::new).push(i);
    }
    groups.into_values().filter(|g| g.len() > 1).collect()
}

/// A macro parameter is visible only in its replacement list. Avoid
/// capturing identifiers there, including aliases inside typed literals
/// like l(42). All other letters are free, even names of other macros.
fn letters(body: &[Tok], spelling: &Spelling) -> impl Iterator<Item = String> {
    let mut used = [false; 128];
    for token in body {
        let word = match token {
            Tok::Name(n) => spelling.names.get(n),
            Tok::Word(w) => Some(spelling.words.get(w).unwrap_or(w)),
            Tok::Punct(_) | Tok::Pre(_) | Tok::Lit(_) | Tok::Comment(_) | Tok::Nl => None,
        };
        if let Some(&c) = word.and_then(|w| w.as_bytes().first()) {
            if c.is_ascii_alphabetic() {
                used[c as usize] = true;
            }
        }
    }
    ('a'..='z')
        .chain('A'..='Z')
        .filter(move |&c| !used[c as usize])
        .map(|c| c.to_string())
}

pub(super) fn share(
    parts: &mut [&mut C],
    spelling: &Spelling,
    mut free: impl Iterator<Item = String>,
) -> Vec<bool> {
    let mut shared = vec![false; parts.len()];
    for part in parts.iter_mut() {
        part.0.retain(|t| !matches!(t, Tok::Comment(_) | Tok::Nl));
    }
    for group in groups(parts) {
        let name = free.next().expect("unbounded names");
        let mut body = parts[group[0]].0.clone();
        let mut params = Vec::new();
        let mut available = letters(&body, spelling).chain(free.by_ref().filter(|s| s.len() > 1));
        let mut args = vec![Vec::new(); group.len()];
        let mut columns = BTreeMap::new();
        // Equal columns share a parameter. The two occurrences of a type
        // name, for example, must agree in every member of this group.
        for (i, token) in body.iter_mut().enumerate() {
            if fixed(token).is_some() || group.iter().all(|&j| parts[j].0[i] == *token) {
                continue;
            }
            let column: Vec<_> = group.iter().map(|&j| &parts[j].0[i]).collect();
            let next = columns.len();
            let k = *columns.entry(column).or_insert_with(|| {
                for (row, &j) in args.iter_mut().zip(&group) {
                    row.push(C(vec![parts[j].0[i].clone()]));
                }
                next
            });
            if k == params.len() {
                params.push(available.next().expect("unbounded names"));
            }
            *token = Tok::Word(params[k].clone());
        }
        let signature = params.join(",");
        let compact = |c: &C| print(c, Style::Compact, spelling, &mut 0);
        let mut def = format!("#define {name}({signature}) ");
        if def.len() >= COMPACT_WIDTH {
            continue;
        }
        let mut column = def.len();
        def += &super::write(&body, Style::Compact, spelling, &mut column, true);
        if def.lines().any(|line| line.len() > COMPACT_WIDTH) {
            continue;
        }
        let mut calls: Vec<_> = args
            .iter()
            .map(|row| c!("{}({})", name.as_str(), joined(row, ",")))
            .collect();
        let old: usize = group.iter().map(|&i| compact(parts[i]).len()).sum();
        let new: usize = calls.iter().map(|c| compact(c).len()).sum();
        // The directive needs its own line, at most two extra newlines.
        if new + def.len() + 2 < old {
            calls[0].0.insert(0, Tok::Pre(def));
            for (&i, call) in group.iter().zip(calls) {
                *parts[i] = call;
                shared[i] = true;
            }
        }
    }
    shared
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{prepare, text, Name};

    #[test]
    fn parameter_letters_avoid_the_names_in_the_replacement_list() {
        let mut spelling = Spelling::default();
        spelling.words.insert("return".into(), "a".into());
        spelling.names.insert(Name::Local(0), "b".into());
        spelling.names.insert(Name::Int(42), "c(42)".into());
        let body = c!("return {} + {} + d;", Name::Local(0), Name::Int(42));
        let mut free = letters(&body.0, &spelling);
        assert_eq!(free.next().as_deref(), Some("e"));
        assert_eq!(free.next().as_deref(), Some("f"));
    }

    #[test]
    #[allow(clippy::disallowed_methods)]
    fn repeated_integers_keep_their_type_and_sign_in_shared_definitions() {
        let mut functions = Vec::new();
        for i in 0..16 {
            let mut f = c!(
                "constexpr auto {}() {{ return {} + {}; }}",
                Name::Fn(i),
                Name::Int(-3),
                Name::Int(i as i64)
            );
            f.push(c!(
                "static_assert({}() == {});",
                Name::Fn(i),
                Name::Int(i as i64 - 3)
            ));
            f.push(c!(
                "static_assert(sizeof({}()) == sizeof(int64_t));",
                Name::Fn(i)
            ));
            functions.push(f);
        }
        let mut main = c!(
            "static_assert({} + {} == -1); int main() {{}}",
            Name::Int(i64::MIN),
            Name::Int(i64::MAX)
        );
        let mut parts: Vec<_> = functions.iter_mut().collect();
        parts.push(&mut main);
        let s = prepare(&mut parts, Style::Compact);
        assert!(s.macros.contains_key(&s.names[&Name::Int(-3)]));
        assert!(!s.macros.contains_key(&s.names[&Name::Int(i64::MAX)]));
        let mut code = C::from("#include <cstdint>\n");
        code.push(s.defines());
        for f in functions {
            code.push(f);
        }
        code.push(main);
        let source = print(&code, Style::Compact, &s, &mut 0);
        crate::cxx::build(source.as_bytes(), &["-std=c++17", "-x", "c++"]).unwrap();
    }

    #[test]
    #[allow(clippy::disallowed_methods)]
    fn expansion_preserves_each_name_literal_and_repeated_argument() {
        let mut parts = Vec::new();
        let types = ["int64_t", "uint64_t", "uint8_t", "__int128", "double"];
        for (i, ty) in types.into_iter().enumerate() {
            let mut part = C(vec![Tok::Comment(format!("function {i}"))]);
            let f = Name::Fn(i);
            let v = Name::Local(i);
            part.push(c!("constexpr {} {}(int {}) {{", ty, f, v));
            part.push("static_assert(1 == 1);".repeat(360).as_str());
            // The two numbers agree in the first definition alone.
            part.push(c!(
                "return {} * {} + {} + sizeof(\"x,y\"); }}",
                v,
                text(i + 1),
                text(2 * i + 1)
            ));
            parts.push(part);
        }
        let mut check = C::default();
        for (i, ty) in types.into_iter().enumerate() {
            check.push(c!(
                "static_assert(std::is_same_v<decltype({}(3)), {}>);",
                Name::Fn(i),
                ty
            ));
            check.push(c!(
                "static_assert({}(3) == {});",
                Name::Fn(i),
                text(5 * i + 8)
            ));
        }
        check.push("int main() {}");
        parts.push(check);
        let original = parts.clone();
        prepare(&mut parts.iter_mut().collect::<Vec<_>>(), Style::Readable);
        assert_eq!(parts, original);
        let s = prepare(&mut parts.iter_mut().collect::<Vec<_>>(), Style::Compact);
        assert!(matches!(parts[0].0.first(), Some(Tok::Pre(_))));
        let mut code = C::from("#include <cstdint>\n#include <type_traits>\n");
        code.push(s.defines());
        for part in parts {
            code.push(part);
        }
        let source = print(&code, Style::Compact, &s, &mut 0);
        assert!(source.contains("\\\n "));
        assert!(source.lines().all(|line| line.len() <= COMPACT_WIDTH));
        crate::cxx::build(source.as_bytes(), &["-std=c++17", "-x", "c++"]).unwrap();
    }

    #[test]
    fn repeated_type_helpers_keep_their_own_type_arguments() {
        let mut parts: Vec<_> = (0..4)
            .map(|i| {
                let ty = Name::Struct(i);
                c!(
                    "static {} cpl_clone(const {}& x); static void cpl_drop({}& x);",
                    ty,
                    ty,
                    ty
                )
            })
            .collect();
        prepare(&mut parts.iter_mut().collect::<Vec<_>>(), Style::Compact);
        assert!(matches!(parts[0].0.first(), Some(Tok::Pre(_))));
        for (i, part) in parts.iter().enumerate() {
            let args: Vec<_> = part
                .0
                .iter()
                .filter(|t| matches!(t, Tok::Name(_)))
                .collect();
            assert_eq!(args, [&Tok::Name(Name::Struct(i))]);
        }
    }

    #[test]
    fn a_directive_stays_out_of_macros() {
        let mut part = C(vec![Tok::Comment("f".to_string())]);
        part.push("#define x 1\n");
        let mut other = part.clone();
        assert!(groups(&[&mut part, &mut other]).is_empty());
    }
}
