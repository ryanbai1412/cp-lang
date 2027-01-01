//! Rename (editor/features/navigation.md §1): every name of a declaration in the snapshot's
//! files written again, kept only when the renamed program names everything as before, one to
//! one, and says the same diagnostics. The uses are the checker's; nothing searches the text.
use super::{DeclRef, Depth, Snapshot};
use crate::Answer;
use cpl_diag::{Diagnostic, FileId, Span};
use cpl_driver::host::{self, DeclKey, Indexed};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// One name a rename writes again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub file: FileId,
    pub range: Span,
    pub text: String,
}

/// Why a rename is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenameError {
    /// Declared in std or a library, outside the workspace's files.
    NotInWorkspace,
    /// The new name is not one identifier, or is a keyword.
    InvalidName,
    /// Renamed, the name at `at` would name something else, or the program would say something
    /// new there; or the name at `at` is not written as the declaration's name.
    Conflict { at: (FileId, Span) },
    /// No name in the snapshot names the declaration.
    Stale,
    /// The new name is the name already.
    Unchanged,
    /// The compiler failed on the renamed program; the message says how.
    Internal(String),
}

/// Each file's names of the declaration, in order.
type Uses = BTreeMap<FileId, Vec<Span>>;

pub(super) fn rename(
    s: &Snapshot,
    decl: &DeclRef,
    to: &str,
) -> Answer<Result<Vec<Edit>, RenameError>> {
    let mut uses = Uses::new();
    let mut old = None;
    for (id, text) in &s.0.files {
        let file = s.file(id).expect("a file the snapshot holds");
        let named = (file.names()?.names.iter()).filter(|n| n.decl.as_ref() == Some(&decl.key));
        for n in named {
            if n.declares && old.is_none() {
                old = Some(text[n.at.start as usize..n.at.end as usize].to_string());
            }
            uses.entry(id.clone()).or_default().push(n.at);
        }
    }
    if uses.is_empty() {
        return Ok(Err(RenameError::Stale));
    }
    let Some(old) = old else {
        return Ok(Err(RenameError::NotInWorkspace));
    };
    if !host::is_name(to) {
        return Ok(Err(RenameError::InvalidName));
    }
    if old == to {
        return Ok(Err(RenameError::Unchanged));
    }
    let mut edits = Vec::new();
    let mut edited = BTreeMap::new();
    for (id, spans) in uses.iter_mut() {
        spans.sort_by_key(|s| s.start);
        spans.dedup();
        let text = &s.0.files[id];
        let mut out = String::with_capacity(text.len());
        let mut done = 0;
        for &at in spans.iter() {
            if text[at.start as usize..at.end as usize] != *old {
                return Ok(Err(RenameError::Conflict {
                    at: (id.clone(), at),
                }));
            }
            out.push_str(&text[done..at.start as usize]);
            out.push_str(to);
            done = at.end as usize;
            edits.push(Edit {
                file: id.clone(),
                range: at,
                text: to.to_string(),
            });
        }
        out.push_str(&text[done..]);
        edited.insert(id.clone(), Arc::<str>::from(out));
    }
    let grow = to.len() as i64 - old.len() as i64;
    Ok(same(s, &uses, &edited, grow)?.map(|()| edits))
}

/// Whether the program with `edited` names everything the snapshot's names, one to one, and
/// says the same diagnostics, file by file. It is built on a fork of the snapshot's database,
/// so no edit waits for it.
fn same(
    s: &Snapshot,
    uses: &Uses,
    edited: &BTreeMap<FileId, Arc<str>>,
    grow: i64,
) -> Answer<Result<(), RenameError>> {
    let fork = s.ask(|db| db.fork())?;
    let internal = |e: cpl_db::db::DbError| RenameError::Internal(e.to_string());
    for (id, text) in edited {
        if let Err(e) = host::retext(&fork, id, text.clone()) {
            return Ok(Err(internal(e)));
        }
    }
    let config = s.config();
    let mut pairs = Pairs::default();
    for id in s.0.files.keys() {
        let file = s.file(id).expect("a file the snapshot holds");
        let shift = Shift {
            edits: uses.get(id).map_or(&[][..], Vec::as_slice),
            grow,
        };
        let new = match host::names(&fork, id, config.judge.clone(), config.checks) {
            Ok(new) => new,
            Err(e) => return Ok(Err(internal(e))),
        };
        let conflict = |at: Span| {
            Ok(Err(RenameError::Conflict {
                at: (id.clone(), at),
            }))
        };
        if let Some(at) = pairs.first_difference(&file.names()?.names, &new.names, &shift) {
            return conflict(at);
        }
        let said = host::checked(&fork, id, config.judge.clone(), config.checks);
        let after = s.sorted(said.into_iter().map(|(_, d)| d).collect());
        if let Some(at) = new_diagnostic(&file.diagnostics(Depth::Full)?, &after, &shift) {
            return conflict(at);
        }
    }
    Ok(Ok(()))
}

/// Where writing a name `grow` bytes longer over each of `edits` (in order, apart) moves the
/// offsets of their file.
struct Shift<'a> {
    edits: &'a [Span],
    grow: i64,
}

impl Shift<'_> {
    fn on(&self, s: Span) -> Span {
        let at = |at: u32| {
            let before = self.edits.iter().filter(|e| e.end <= at).count() as i64;
            (at as i64 + self.grow * before) as u32
        };
        Span::new(at(s.start), at(s.end))
    }

    fn back(&self, s: Span) -> Span {
        let at = |at: u32| {
            let moved = |(i, e): &(usize, &Span)| e.end as i64 + self.grow * (*i as i64 + 1);
            let before = (self.edits.iter().enumerate())
                .filter(|e| moved(e) <= at as i64)
                .count() as i64;
            (at as i64 - self.grow * before) as u32
        };
        Span::new(at(s.start), at(s.end))
    }
}

/// The old program's declarations paired one to one with the renamed program's, whose keys
/// may differ by the new name and by moved offsets.
#[derive(Default)]
struct Pairs {
    on: HashMap<DeclKey, DeclKey>,
    back: HashMap<DeclKey, DeclKey>,
}

impl Pairs {
    /// Where the names `old` and `new` of one file first differ, in the old text: a name only
    /// one has, or one naming a declaration paired with another.
    fn first_difference(
        &mut self,
        old: &[Indexed],
        new: &[Indexed],
        shift: &Shift,
    ) -> Option<Span> {
        let by_place = |names: &[Indexed]| {
            let mut v: Vec<(Span, bool, Option<DeclKey>)> = (names.iter())
                .map(|n| (n.at, n.declares, n.decl.clone()))
                .collect();
            v.sort_by_key(|n| (n.0.start, n.0.end));
            v
        };
        let (old, new) = (by_place(old), by_place(new));
        for i in 0..old.len().max(new.len()) {
            match (old.get(i), new.get(i)) {
                (Some(o), Some(n))
                    if shift.on(o.0) == n.0 && o.1 == n.1 && self.pair(&o.2, &n.2) => {}
                (Some(o), _) => return Some(o.0),
                (None, Some(n)) => return Some(shift.back(n.0)),
                (None, None) => break,
            }
        }
        None
    }

    fn pair(&mut self, old: &Option<DeclKey>, new: &Option<DeclKey>) -> bool {
        match (old, new) {
            (None, None) => true,
            (Some(o), Some(n)) => {
                let on = self.on.entry(o.clone()).or_insert_with(|| n.clone());
                let back = self.back.entry(n.clone()).or_insert_with(|| o.clone());
                on == n && back == o
            }
            _ => false,
        }
    }
}

/// Where `after`, the renamed program's diagnostics, first says what `before` does not, by
/// code, or first leaves out what it says; in the old text.
fn new_diagnostic(before: &[Diagnostic], after: &[Diagnostic], shift: &Shift) -> Option<Span> {
    let left = match remaining_codes(before, after) {
        Ok(left) => left,
        Err(span) => return Some(shift.back(span)),
    };
    let missing = |d: &&Diagnostic| left.get(d.code.0).is_some_and(|n| *n > 0);
    before.iter().find(missing).map(|d| d.span)
}

/// Codes left after matching each diagnostic in the edited program to one
/// in the original. A fix may remove errors, while a rename must preserve them.
pub(super) fn remaining_codes(
    before: &[Diagnostic],
    after: &[Diagnostic],
) -> Result<HashMap<&'static str, usize>, Span> {
    let mut left: HashMap<&str, usize> = HashMap::new();
    for d in before {
        *left.entry(d.code.0).or_default() += 1;
    }
    for d in after {
        match left.get_mut(d.code.0) {
            Some(n) if *n > 0 => *n -= 1,
            _ => return Err(d.span),
        }
    }
    Ok(left)
}
