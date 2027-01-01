//! Completion (editor/features/complete.md): what a cursor can take, read from the checker's
//! facts at the cursor, never guessed from the text around it.
use cpl_diag::Span;
use cpl_driver::host;
use std::collections::BTreeSet;

/// At most this many items answer; `truncated` says when more matched (complete.md §1).
pub const MAX_ITEMS: usize = 200;

/// What completion offers at a cursor, best first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Completions {
    pub items: Vec<Completion>,
    pub truncated: bool,
}

/// One name completion offers (complete.md §2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    pub label: String,
    pub kind: CompletionKind,
    /// Its signature or type in one line.
    pub detail: String,
    /// The edit that inserts it, replacing the typed prefix: `(Span, String)` like
    /// `format_edits`'s until `TextEdit` lands in cpl-diag (core.md §8).
    pub insert: (Span, String),
    /// Only for a callable member: whether it accepts an empty argument list.
    pub call_empty: Option<bool>,
    /// Edits besides `insert`: the `use` line that brings in a name from outside the view.
    pub edits: Vec<(Span, String)>,
    /// Its declaration head on one line, which `detail` is unless a `use` line is.
    pub head: Option<String>,
    /// What it gives where it is written: a fn's result type, a field's or a local's type.
    pub gives: Option<String>,
    pub docs: Option<String>,
    /// The doc in parts, for a client that lays out a row's cost and gloss and a card.
    pub card: Option<crate::Card>,
    /// The alternative spelling that matched, e.g. `C++ lower_bound` or `operator in`.
    pub alias: Option<host::Foreign>,
    /// Its rank, from 0: the items come in this order.
    pub sort: u32,
}

/// What kind of name an item is, in the order kinds rank (complete.md §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CompletionKind {
    Field,
    Method,
    Local,
    Param,
    TypeParam,
    Function,
    Constant,
    /// A core type or an alias: a core type ranks before std's structs.
    Type,
    Struct,
    Enum,
    Variant,
    Domain,
    Trait,
    Keyword,
}

/// How a label matches the typed prefix, best first (complete.md §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Operator,
    Prefix,
    CaselessPrefix,
    Subsequence,
}

/// What completion offers at byte `at` of `text`, whose name index is `index`: the types a type
/// position takes, the members of the member hole at `at`, or the names seen at a bare name or
/// where a value may go.
pub fn complete(root: &crate::Tree, text: &str, index: &host::Index, at: u32) -> Completions {
    if let Some(c) = use_path(text, index, at) {
        return c;
    }
    if let Some(t) = crate::cursor::type_at(root, text, at) {
        return types(text, index, &t);
    }
    use crate::cursor::Qualified;
    let domain = match crate::cursor::qualified_at(root, text, at) {
        Some(Qualified::Args(callee, t)) if takes_type_args(text, index, callee) => {
            return types(text, index, &t);
        }
        Some(Qualified::Member(base, range, params)) => {
            domain_base(text, index, base, params.as_deref()).then_some(range)
        }
        Some(Qualified::Args(..)) | None => None,
    };
    let touching = |n: &&host::Indexed| n.at.start <= at && at <= n.at.end;
    let members = || index.domain_members.iter().map(Candidate::of);
    let name = index.names.iter().filter(touching).find(|n| !n.declares);
    if let Some(range) = domain.filter(|_| !name.is_some_and(|n| n.member)) {
        return ranked(text, range, members().collect());
    }
    let Some(name) = name else {
        if let Some(range) = crate::cursor::bare_name_at(root, at) {
            return bare(root, text, index, range);
        }
        return match crate::cursor::value_may_start(root, text, at) {
            true => bare(root, text, index, Span::new(at, at)),
            false => Completions::default(),
        };
    };
    let range = Span::new(name.at.start, at);
    // After `recv.`: a member hole offers its members, and a member that resolved none yet.
    if name.member {
        let named = named_members(text, index, name.at);
        let offered = name
            .offered
            .iter()
            .flat_map(|o| o.iter())
            .map(|o| Candidate {
                named: named.contains(o.name.as_str()),
                ..Candidate::of(o)
            });
        let mut candidates: Vec<_> = offered.collect();
        if domain.is_some() {
            candidates.extend(members());
        }
        return ranked(text, range, candidates);
    }
    bare(root, text, index, range)
}

/// An incomplete type path may have no use recorded. Only there consult the
/// module's domains; for expressions the actual receiver always decides.
fn domain_base(text: &str, index: &host::Index, base: Span, params: Option<&[String]>) -> bool {
    if let Some(n) = index
        .names
        .iter()
        .find(|n| n.at == base && n.decl.is_some())
    {
        return n.item_kind == Some(host::OfferKind::Domain)
            || matches!(n.decl, Some(host::DeclKey::Domain { .. }));
    }
    let Some(params) = params else { return false };
    let Some(name) = text.get(base.start as usize..base.end as usize) else {
        return false;
    };
    !params.iter().any(|p| p == name)
        && index
            .module
            .iter()
            .any(|o| o.kind == host::OfferKind::Domain && o.name == name)
}

/// In a `use std.` line: the std modules after `std.`, then after `std.m.` the names `m`
/// exports. A module shows as a `Type`, as the wire's kinds have no module.
fn use_path<'a>(text: &str, index: &'a host::Index, at: u32) -> Option<Completions> {
    let line = text.get(..at as usize)?.rsplit('\n').next()?;
    let path = line.trim_start().strip_prefix("use ")?.trim_start();
    let path = path.rsplit(['{', ',']).next()?.trim_start();
    let (parent, typed) = path.rsplit_once('.')?;
    if !typed.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    let range = Span::new(at - typed.len() as u32, at);
    let module = |m: &str| m.strip_prefix("std.").unwrap_or(m).to_string();
    let parent = parent.rsplit(['{', ',', ' ']).next().unwrap_or(parent);
    let candidates: Vec<Candidate<'a>> = if parent == "std" {
        let mods: BTreeSet<&str> = (index.exports.iter())
            .map(|(_, m)| {
                m.strip_prefix("std.")
                    .unwrap_or(m)
                    .split('.')
                    .next()
                    .unwrap_or(m)
            })
            .collect();
        mods.into_iter()
            .map(|m| Candidate::own(m, CompletionKind::Type, None))
            .collect()
    } else {
        let parent = module(parent);
        let names = (index.exports.iter()).filter(|(_, m)| module(m) == parent);
        names.map(|(o, _)| Candidate::of(o)).collect()
    };
    (!candidates.is_empty()).then(|| ranked(text, range, candidates))
}

/// Whether the name at `callee` names a type or a fn, so a `<` after it opens type arguments:
/// neither is a value a comparison could take. Read as a comparison's operand, a type's name
/// resolves to nothing, so the module's view says what it names.
fn takes_type_args(text: &str, index: &host::Index, callee: Span) -> bool {
    let named = index.names.iter().find(|n| n.at == callee);
    match named {
        Some(n) if n.decl.is_some() => n.item_kind.is_some_and(opens_type_args),
        Some(_) | None => {
            let name = text.get(callee.start as usize..callee.end as usize);
            (index.module.iter()).any(|o| Some(o.name.as_str()) == name && opens_type_args(o.kind))
        }
    }
}

fn opens_type_args(kind: host::OfferKind) -> bool {
    use host::OfferKind as K;
    match kind {
        K::Struct | K::Enum | K::Alias | K::Fn => true,
        K::Field | K::Method | K::Const | K::Variant | K::Domain | K::Trait | K::Prim => false,
        K::Context => false,
    }
}

/// The members the file names on any receiver, but at `at`: the program's own vocabulary,
/// which ranks a member it already uses ahead of one it never has.
fn named_members<'a>(text: &'a str, index: &host::Index, at: Span) -> BTreeSet<&'a str> {
    let elsewhere = |n: &&host::Indexed| n.member && n.decl.is_some() && n.at != at;
    (index.names.iter().filter(elsewhere))
        .filter_map(|n| text.get(n.at.start as usize..n.at.end as usize))
        .collect()
}

/// A bare name at `range`, or a value with nothing typed: the locals and params seen there,
/// then the fns and consts of the module's view that no local hides. A type's name is a value
/// only called or as a path's head, so before any other token it is not offered; with nothing
/// after it on the line, where `(` or `.` usually comes next, it ranks after every value
/// (complete.md §5).
fn bare(root: &crate::Tree, text: &str, index: &host::Index, range: Span) -> Completions {
    let after = crate::cursor::after_name(root, text, range.end);
    let takes = |k: host::OfferKind| match after {
        crate::cursor::Follows::Other => k.is_bare_value(),
        crate::cursor::Follows::Call
        | crate::cursor::Follows::Path
        | crate::cursor::Follows::End => k.is_bare_value() || k.is_type(),
    };
    let later = |k: host::OfferKind| after == crate::cursor::Follows::End && !k.is_bare_value();
    let params = crate::cursor::size_generics(root, range.end);
    let mut candidates: Vec<_> = (params.iter())
        .map(|g| Candidate::own(g, CompletionKind::TypeParam, None))
        .collect();
    candidates.extend(seen(index, range.start, range.end));
    let prefix = text
        .get(range.start as usize..range.end as usize)
        .unwrap_or("");
    let arguments = crate::call::argument_labels(root, text, &index.names, range);
    for (label, detail) in &arguments {
        if label.starts_with(prefix) {
            candidates.push(Candidate {
                argument: Some(detail),
                named: !prefix.is_empty(),
                ..Candidate::own(label, CompletionKind::Param, None)
            });
        }
    }
    if after == crate::cursor::Follows::End && prefix.len() >= 2 {
        let mut words = declarations(prefix).peekable();
        if words.peek().is_some() && crate::cursor::statement_name(root, range) {
            candidates
                .extend(words.map(|word| Candidate::own(word, CompletionKind::Keyword, None)));
        }
    }
    with_module(text, range, index, candidates, takes, later)
}

fn declarations(prefix: &str) -> impl Iterator<Item = &'static str> + '_ {
    use cpl_syntax::TokenKind::*;
    cpl_syntax::grammar::KEYWORD_KINDS
        .iter()
        .filter(move |(word, kind)| {
            matches!(
                kind,
                Let | Var | Fn | Struct | Enum | Domain | Type | Const | Trait | Impl | Use
            ) && word.starts_with(prefix)
                && *word != prefix
        })
        .map(|&(word, _)| word)
}

/// Both values and types see the module's names and matching auto-imports,
/// unless a local binding or generic parameter hides the name.
fn with_module<'a>(
    text: &str,
    range: Span,
    index: &'a host::Index,
    mut candidates: Vec<Candidate<'a>>,
    takes: impl Fn(host::OfferKind) -> bool,
    later: impl Fn(host::OfferKind) -> bool,
) -> Completions {
    let local: std::collections::HashSet<&str> = candidates.iter().map(|c| c.name).collect();
    let typed = text
        .get(range.start as usize..range.end as usize)
        .unwrap_or("");
    let visible = index.module.iter().map(|o| (o, None));
    let imports = index.importable.iter().map(|(o, m)| (o, Some(m.as_str())));
    for (o, import) in visible.chain(imports) {
        if !takes(o.kind) || local.contains(o.name.as_str()) {
            continue;
        }
        if import.is_some() && !imports_for(typed, &o.name) && alias(typed, o.foreign).is_none() {
            continue;
        }
        candidates.push(Candidate {
            later: later(o.kind),
            import,
            ..Candidate::of(o)
        });
    }
    ranked(text, range, candidates)
}

/// Whether a name outside the view is offered, with its `use`, for what is typed: from the
/// second letter, by prefix only, as rust-analyzer's flyimport, so std's ~900 names don't
/// bury the module's own after one keystroke.
fn imports_for(typed: &str, name: &str) -> bool {
    typed.len() >= 2 && (name.get(..typed.len())).is_some_and(|p| p.eq_ignore_ascii_case(typed))
}

/// A type position: the type parameters around it, then the types of the module's view that
/// none hides; a bound takes the view's traits.
fn types<'a>(text: &str, index: &'a host::Index, t: &'a crate::cursor::TypeAt) -> Completions {
    let (candidates, takes): (Vec<_>, fn(host::OfferKind) -> bool) = match t.slot {
        crate::cursor::TypeSlot::Type => {
            let param = |g: &'a String| Candidate::own(g, CompletionKind::TypeParam, None);
            (
                t.generics.iter().map(param).collect(),
                host::OfferKind::is_type,
            )
        }
        crate::cursor::TypeSlot::Bound => (Vec::new(), |k| k == host::OfferKind::Trait),
    };
    with_module(text, t.range, index, candidates, takes, |_| false)
}

/// A name completion may offer, before it is matched and ranked.
pub(crate) struct Candidate<'a> {
    pub(crate) name: &'a str,
    /// Declaration of a named argument whose label includes the colon.
    argument: Option<&'a str>,
    pub(crate) kind: CompletionKind,
    pub(crate) shown: Option<&'a host::Shown>,
    /// Declared in this file, as every local is: it ranks before a library's names.
    pub(crate) own: bool,
    /// How a member is written: it ranks members.
    pub(crate) standing: &'a host::Standing,
    pub(crate) call_empty: Option<bool>,
    /// A member the file names elsewhere: it ranks before one it never names.
    pub(crate) named: bool,
    /// How a member's type meets the type its place wants: one that fits ranks first among
    /// matches, and one that clashes keeps its place, as it may start the value (`xs.len > 0`).
    pub(crate) fit: host::TypeFit,
    /// A type's name where only the `(` or `.` still to come makes it a value: it ranks after
    /// every value that matches as well.
    pub(crate) later: bool,
    /// The std module a name outside the view comes from: it ranks after every name in the
    /// view that matches as well, and brings its `use` line.
    pub(crate) import: Option<&'a str>,
    /// What other libraries call it: typing one offers it.
    pub(crate) foreign: &'a [host::Foreign],
}

impl<'a> Candidate<'a> {
    // Hover has a separate type line for locals. Completion clients that
    // render only LSP detail need the declaration and type together.
    fn head(&self) -> Option<String> {
        if let Some(detail) = self.argument {
            return Some(detail.to_owned());
        }
        let shown = self.shown?;
        if let (CompletionKind::Local, Some(ty)) = (self.kind, &shown.ty) {
            return Some(format!("{}: {ty}", shown.title));
        }
        Some(shown.title.clone())
    }

    /// A name this file declares, a local or a type parameter, which ranks by `own` alone.
    fn own(name: &'a str, kind: CompletionKind, shown: Option<&'a host::Shown>) -> Candidate<'a> {
        Candidate {
            name,
            argument: None,
            kind,
            shown,
            own: true,
            standing: &host::Standing::Called,
            call_empty: None,
            named: false,
            fit: host::TypeFit::Open,
            later: false,
            import: None,
            foreign: &[],
        }
    }

    fn of(o: &'a host::Offer) -> Candidate<'a> {
        let kind = offered(o.kind);
        let shown = o.shown.as_deref();
        Candidate {
            name: &o.name,
            argument: None,
            kind,
            shown,
            own: o.own,
            standing: &o.standing,
            call_empty: o.call_empty,
            named: false,
            fit: o.fit,
            later: false,
            import: None,
            foreign: o.foreign,
        }
    }
}

fn offered(kind: host::OfferKind) -> CompletionKind {
    match kind {
        host::OfferKind::Field => CompletionKind::Field,
        host::OfferKind::Method => CompletionKind::Method,
        host::OfferKind::Fn => CompletionKind::Function,
        host::OfferKind::Const | host::OfferKind::Context => CompletionKind::Constant,
        host::OfferKind::Struct => CompletionKind::Struct,
        host::OfferKind::Enum => CompletionKind::Enum,
        host::OfferKind::Variant => CompletionKind::Variant,
        host::OfferKind::Domain => CompletionKind::Domain,
        host::OfferKind::Trait => CompletionKind::Trait,
        host::OfferKind::Alias | host::OfferKind::Prim => CompletionKind::Type,
    }
}

/// The locals, params and top-level values seen at `at`, in a name starting at `from`: each
/// binder seen from before `from` whose innermost scope holds `at`, the latest binder of a name
/// shadowing the others (editor/resolution.md §5).
fn seen(index: &host::Index, from: u32, at: u32) -> Vec<Candidate<'_>> {
    let mut by_name = std::collections::BTreeMap::new();
    for n in (index.names.iter()).filter(|n| n.declares && n.seen_from < from) {
        let Some((name, kind, top)) = n.decl.as_ref().and_then(binder) else {
            continue;
        };
        let holds = |s: &&Span| s.start <= n.at.start && n.at.end <= s.end;
        let scope = index.scopes.iter().rev().find(holds);
        if top || scope.is_some_and(|s| s.start <= at && at <= s.end) {
            // A body's own type is a local its fact says is a type.
            let kind = n.item_kind.map_or(kind, offered);
            let shown = n.shown.as_deref();
            by_name.insert(name, Candidate::own(name, kind, shown));
        }
    }
    by_name.into_values().collect()
}

/// The name a binder declares, its kind, and whether it is a top-level value, seen in the
/// whole file after it.
fn binder(decl: &host::DeclKey) -> Option<(&str, CompletionKind, bool)> {
    if let host::DeclKey::Local { name, .. } = decl {
        Some((name, CompletionKind::Local, false))
    } else if let host::DeclKey::Param { name, .. } = decl {
        Some((name, CompletionKind::Param, false))
    } else if let host::DeclKey::TopValue { name, .. } = decl {
        Some((name, CompletionKind::Local, true))
    } else {
        None
    }
}

/// The candidates that match the text in `range`, ranked, each inserted over `range`.
pub(crate) fn ranked<'a>(text: &str, range: Span, candidates: Vec<Candidate<'a>>) -> Completions {
    let Some(prefix) = text.get(range.start as usize..range.end as usize) else {
        return Completions::default();
    };
    // A foreign name ranks as if it were the name, after a real name that matches as well; a
    // name that only holds the typed letters in order gives way to it.
    let matched = |c: Candidate<'a>| {
        // An entire operator word is more specific than the start of a method name.
        if let host::Standing::WordOperator(op) = c.standing {
            if prefix == op && prefix != c.name {
                let spelling = host::Foreign {
                    lib: "operator",
                    name: op.clone(),
                };
                return Some((Fit::Operator, Some(spelling), c));
            }
        }
        match (fit(prefix, c.name), alias(prefix, c.foreign)) {
            (None | Some(Fit::Subsequence), Some(a)) => {
                Some((Fit::CaselessPrefix, Some(a.clone()), c))
            }
            (fit, _) => Some((fit?, None, c)),
        }
    };
    let mut fits: Vec<_> = candidates.into_iter().filter_map(matched).collect();
    fits.sort_by_key(|(fit, alias, c)| {
        let standing = match c.standing {
            host::Standing::WordOperator(_) => &host::Standing::Read,
            other => other,
        };
        let common = *standing == host::Standing::Common;
        let fits = c.fit == host::TypeFit::Fits;
        (
            *fit,
            alias.is_some(),
            c.import.is_some(),
            c.later,
            common,
            !fits,
            !c.own,
            !c.named,
            standing,
            c.kind,
            c.name,
        )
    });
    let truncated = fits.len() > MAX_ITEMS;
    let items = (fits.into_iter().take(MAX_ITEMS).zip(0..))
        .map(|((_, alias, c), sort)| {
            let head = c.head();
            Completion {
                alias,
                label: c.name.to_string(),
                kind: c.kind,
                detail: match c.import {
                    Some(m) => format!("use {m}.{}", c.name),
                    None if c.kind == CompletionKind::Keyword => "keyword".to_string(),
                    None => head.clone().unwrap_or_default(),
                },
                insert: (
                    range,
                    if c.argument.is_some() {
                        format!("{} ", c.name)
                    } else {
                        c.name.to_string()
                    },
                ),
                call_empty: c.call_empty,
                edits: (c.import.iter())
                    .map(|m| cpl_diag::use_edit(text, m, c.name))
                    .collect(),
                gives: head.as_deref().and_then(gives),
                head,
                docs: c
                    .shown
                    .and_then(|s| s.docs.as_deref().map(crate::plain::hover)),
                card: c.shown.and_then(crate::shown_card),
                sort,
            }
        })
        .collect();
    Completions { items, truncated }
}

/// The type the head `title` gives: after a fn's `->`, or after the `:` of a field or local.
/// A fn that returns nothing, and a head that states no type, give none.
fn gives(title: &str) -> Option<String> {
    use cpl_syntax::ast::{self, AstNode};
    let root = cpl_syntax::tree(title);
    if let Some(f) = root.descendants().find_map(ast::FnDecl::cast) {
        let span = f.ret()?.syntax().span();
        let ret = title.get(span.start as usize..span.end as usize)?;
        return Some(ret.trim_start_matches("->").trim().to_string());
    }
    let declares = [
        "struct ", "enum ", "trait ", "type ", "domain ", "impl ", "use ",
    ];
    if declares.iter().any(|d| title.starts_with(d)) {
        return None;
    }
    let (_, ty) = title.split_once(": ")?;
    Some(ty.trim().to_string())
}

/// The foreign name `typed` starts, from its second letter. What one types is the part after
/// its last `.` (`modPow` of `BigInteger.modPow`): `it` starts every `itertools` name, and
/// means none of them. A phrase is for search, not typing.
fn alias<'a>(typed: &str, foreign: &'a [host::Foreign]) -> Option<&'a host::Foreign> {
    let typable = |f: &&host::Foreign| {
        let last = f.name.rsplit('.').next().unwrap_or(&f.name);
        let head = last.get(..typed.len());
        !f.name.contains(' ') && head.is_some_and(|p| p.eq_ignore_ascii_case(typed))
    };
    foreign.iter().filter(|_| typed.len() >= 2).find(typable)
}

fn fit(prefix: &str, label: &str) -> Option<Fit> {
    if label.starts_with(prefix) {
        return Some(Fit::Prefix);
    }
    let (prefix, label) = (prefix.to_lowercase(), label.to_lowercase());
    if label.starts_with(&prefix) {
        return Some(Fit::CaselessPrefix);
    }
    let mut rest = label.chars();
    (prefix.chars().all(|c| rest.any(|l| l == c))).then_some(Fit::Subsequence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_foreign_name_offers_ours_from_its_second_letter() {
        let foreign = |lib, name: &str| host::Foreign {
            lib,
            name: name.to_string(),
        };
        let names = [
            foreign("C++", "lower_bound"),
            foreign("Algorithm", "binary search"),
            foreign("Java", "BigInteger.modPow"),
        ];
        let found = |typed| alias(typed, &names).map(|f| f.name.as_str());
        assert_eq!(found("lower_b"), Some("lower_bound"));
        assert_eq!(found("LOW"), Some("lower_bound"));
        assert_eq!(found("l"), None, "one letter is too few");
        assert_eq!(found("modP"), Some("BigInteger.modPow"));
        assert_eq!(
            found("bi"),
            None,
            "a phrase is never typed, nor a qualifier"
        );
        assert_eq!(found("bound"), None, "only from its start");
        let ours = |name| Candidate {
            foreign: &names,
            ..Candidate::own(name, CompletionKind::Function, None)
        };
        let got = ranked(
            "low",
            Span::new(0, 3),
            vec![ours("first_ge"), ours("slow_walk")],
        );
        let labels: Vec<_> = got.items.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["first_ge", "slow_walk"]);
        assert_eq!(got.items[0].alias.as_ref().map(|f| f.lib), Some("C++"));
        assert_eq!(got.items[0].insert.1, "first_ge");
        let real = ranked("fir", Span::new(0, 3), vec![ours("first_ge")]);
        assert_eq!(real.items[0].alias, None, "its own name matched");
    }

    #[test]
    fn a_head_gives_its_result_or_its_type() {
        let g = |t: &str| gives(t);
        assert_eq!(
            g("fn path(self, t: V) -> ?List<V>").as_deref(),
            Some("?List<V>")
        );
        assert_eq!(
            g("fn map<U>(self, f: fn(T) -> U) -> List<U>").as_deref(),
            Some("List<U>")
        );
        assert_eq!(g("fn clear(mut self)"), None);
        assert_eq!(g("Paths.dist: [V]?W").as_deref(), Some("[V]?W"));
        assert_eq!(g("let n: Int").as_deref(), Some("Int"));
        assert_eq!(g("struct P(x: Int)"), None);
        assert_eq!(g("let n"), None);
    }

    #[test]
    fn completion_cuts_at_its_cap() {
        let names: Vec<_> = (0..MAX_ITEMS + 5).map(|i| format!("m{i:03}")).collect();
        let offered = (names.iter()).map(|name| Candidate {
            name,
            argument: None,
            kind: CompletionKind::Method,
            shown: None,
            own: true,
            standing: &host::Standing::Called,
            call_empty: None,
            named: false,
            fit: cpl_driver::host::TypeFit::Open,
            later: false,
            import: None,
            foreign: &[],
        });
        let got = ranked("m", Span::new(0, 1), offered.collect());
        assert!(got.truncated);
        assert_eq!(got.items.len(), MAX_ITEMS);
        assert_eq!(got.items[0].label, "m000");
        assert_eq!(got.items[199].sort, 199);
    }
}
