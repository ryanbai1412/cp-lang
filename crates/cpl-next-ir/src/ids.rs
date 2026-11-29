//! Where a thing is, so that an edit stays local (handbook/design/next/incremental.md): an item
//! by its path, never by a byte offset or by the order modules were loaded in, and a place
//! inside it relative to its start.
use cpl_diag::Span;
use std::sync::Arc;

pub use cpl_diag::FileId;

/// An item by its path: its module, its name, which of that module's items with that name it
/// is (an impl's head, or the k-th block of top-level statements), and the file that holds the
/// module, so two programs' `main`s in one session are two items. What a person reads of it is
/// `module.name`, never the file.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemId {
    pub module: Arc<str>,
    pub name: Arc<str>,
    pub nth: u32,
    pub file: FileId,
}

impl ItemId {
    /// `span` of this item, counted from its start.
    pub fn at(&self, span: Span) -> SourceId {
        SourceId {
            item: self.clone(),
            span,
        }
    }
    /// File `file`, read as `module`, as a whole: what lies before its first item, or in a
    /// file with none.
    pub fn file(file: FileId, module: Arc<str>) -> ItemId {
        ItemId {
            module,
            name: "".into(),
            nth: u32::MAX,
            file,
        }
    }
}

/// A place inside an item: a span counted from the item's start. Where the item itself is
/// in its file is the `spans` table's answer, the only thing a line added above it changes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceId {
    pub item: ItemId,
    pub span: Span,
}

/// A declaration by where it is written: its item and its place among that item's
/// declarations of its kind (a struct's item holds its methods; `at` is the k-th of them).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemKey {
    pub item: ItemId,
    pub at: u32,
}

/// The number an [`Interner`] gave a key, the first time it saw it. Which number a key gets
/// depends on what was seen before, so a number only finds its key again: it has no order and
/// no text, and nothing is kept by it (contracts/02-declarations.md, "Ids").
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ItemNo(pub u32);

/// Numbers keys in the order they are first seen, and never renumbers one. A copy shares the
/// keys seen before it was made (std's), and adds its own apart.
#[derive(Clone)]
pub struct Interner<K> {
    base: Arc<(Vec<K>, std::collections::HashMap<K, u32>)>,
    keys: Vec<K>,
    nos: std::collections::HashMap<K, u32>,
}

impl<K> Default for Interner<K> {
    fn default() -> Self {
        Interner {
            base: Arc::new((Vec::new(), std::collections::HashMap::new())),
            keys: Vec::new(),
            nos: std::collections::HashMap::new(),
        }
    }
}

/// The same keys under the same numbers.
impl<K: Clone + Eq + std::hash::Hash> PartialEq for Interner<K> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len()
            && (0..self.len() as u32).all(|i| self.key(ItemNo(i)) == other.key(ItemNo(i)))
    }
}

impl<K: Clone + Eq + std::hash::Hash> Interner<K> {
    pub fn len(&self) -> usize {
        self.base.0.len() + self.keys.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// `k`'s number: the one it was given, else the next.
    pub fn intern(&mut self, k: &K) -> ItemNo {
        if let Some(n) = self.get(k) {
            return n;
        }
        let n = self.len() as u32;
        self.keys.push(k.clone());
        self.nos.insert(k.clone(), n);
        ItemNo(n)
    }
    pub fn get(&self, k: &K) -> Option<ItemNo> {
        (self.base.1.get(k).or_else(|| self.nos.get(k))).map(|&n| ItemNo(n))
    }
    pub fn key(&self, n: ItemNo) -> &K {
        let i = n.0 as usize;
        match i.checked_sub(self.base.0.len()) {
            Some(j) => &self.keys[j],
            None => &self.base.0[i],
        }
    }
    /// Every key, shared by each copy made from this one.
    pub fn frozen(self) -> Interner<K> {
        let Interner { base, keys, nos } = self;
        let (mut all, mut by) = Arc::try_unwrap(base).unwrap_or_else(|b| (*b).clone());
        all.extend(keys);
        by.extend(nos);
        Interner {
            base: Arc::new((all, by)),
            ..Interner::default()
        }
    }
}

/// An id that is an [`ItemNo`]: a fn's, a struct's, a trait's, a const's or a context's.
pub trait Numbered: Copy {
    fn no(self) -> ItemNo;
    fn of(n: ItemNo) -> Self;
}
