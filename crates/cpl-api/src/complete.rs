//! Completion (editor/features/complete.md): what a cursor can take, read from the checker's
//! facts at the cursor, never guessed from the text around it.
use cpl_diag::Span;
use cpl_driver::host;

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
    /// Edits besides `insert`, such as a `use` line; none yet.
    pub edits: Vec<(Span, String)>,
    pub docs: Option<String>,
    /// Its rank, from 0: the items come in this order.
    pub sort: u32,
}

/// What kind of name an item is, in the order kinds rank (complete.md §3).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CompletionKind {
    Field,
    Method,
}

/// How a label matches the typed prefix, best first (complete.md §3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Prefix,
    CaselessPrefix,
    Subsequence,
}

/// What completion offers at byte `at` of `text`, whose name index is `names`: the members of
/// the member hole at `at`, and nothing elsewhere yet.
pub(crate) fn complete(text: &str, names: &[host::Indexed], at: u32) -> Completions {
    let hole = (names.iter())
        .filter(|n| n.at.start <= at && at <= n.at.end)
        .find_map(|n| Some((n.at.start, n.offered.as_deref()?)));
    let Some((start, offered)) = hole else {
        return Completions::default();
    };
    match text.get(start as usize..at as usize) {
        Some(prefix) => ranked(prefix, Span::new(start, at), offered),
        None => Completions::default(),
    }
}

/// The offers that match `prefix`, ranked, each inserted over `range`.
pub(crate) fn ranked(prefix: &str, range: Span, offered: &[host::Offer]) -> Completions {
    let mut fits: Vec<_> = (offered.iter())
        .filter_map(|o| Some((fit(prefix, &o.name)?, kind(o), o)))
        .collect();
    fits.sort_by(|a, b| (a.0, a.1, &a.2.name).cmp(&(b.0, b.1, &b.2.name)));
    let truncated = fits.len() > MAX_ITEMS;
    let items = (fits.into_iter().take(MAX_ITEMS).zip(0..))
        .map(|((_, kind, o), sort)| Completion {
            label: o.name.clone(),
            kind,
            detail: (o.shown.as_ref()).map_or_else(String::new, |s| s.title.clone()),
            insert: (range, o.name.clone()),
            edits: Vec::new(),
            docs: o.shown.as_ref().and_then(|s| s.docs.clone()),
            sort,
        })
        .collect();
    Completions { items, truncated }
}

fn kind(o: &host::Offer) -> CompletionKind {
    match o.field {
        true => CompletionKind::Field,
        false => CompletionKind::Method,
    }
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
