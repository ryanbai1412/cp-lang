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

/// The number an [`Interner`] gave a key: its module's place, and its place among that
/// module's keys in the order they were first seen. A number depends on its module's place and
/// on what that module interned before, so it only finds its key again: it has no order and no
/// text, and nothing is kept by it (contracts/02-declarations.md, "Ids").
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ItemNo(pub u32);

/// How many low bits of an [`ItemNo`] are its place in its module.
const IN_PLACE: u32 = 20;
const LAST_IN: u32 = (1 << IN_PLACE) - 1;
const LAST_PLACE: u32 = u32::MAX >> IN_PLACE;

/// Numbers each place's keys in the order they are first seen, and never renumbers one, so a
/// place's numbers are the same whatever the other places hold. A copy shares the keys seen
/// before it was made (std's), and adds its own apart.
#[derive(Clone)]
pub struct Interner<K> {
    /// Each place's keys, by their place in it.
    keys: Vec<Arc<Vec<K>>>,
    base: Arc<std::collections::HashMap<K, ItemNo>>,
    nos: Arc<std::collections::HashMap<K, ItemNo>>,
    /// Every number counted from the other end: a test that numbers order nothing.
    reversed: bool,
}

impl<K> Default for Interner<K> {
    fn default() -> Self {
        Interner {
            keys: Vec::new(),
            base: Arc::new(std::collections::HashMap::new()),
            nos: Arc::default(),
            reversed: false,
        }
    }
}

impl<K: Clone + Eq + std::hash::Hash> PartialEq for Interner<K> {
    fn eq(&self, other: &Self) -> bool {
        self.keys == other.keys
    }
}

impl<K: Clone + Eq + std::hash::Hash> Interner<K> {
    /// One whose numbers count down from the last place and the last number in it.
    pub fn reversed() -> Self {
        Interner {
            reversed: true,
            ..Interner::default()
        }
    }
    pub fn len(&self) -> usize {
        self.keys.iter().map(|k| k.len()).sum()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// `k`'s number: the one it was given, else the next in `place`.
    pub fn intern(&mut self, place: u32, k: &K) -> ItemNo {
        if let Some(n) = self.get(k) {
            return n;
        }
        let p = place as usize;
        while self.keys.len() <= p {
            self.keys.push(Arc::default());
        }
        let keys = Arc::make_mut(&mut self.keys[p]);
        let at = keys.len() as u32;
        assert!(
            place <= LAST_PLACE && at <= LAST_IN,
            "key {at} of place {place} has no ItemNo"
        );
        keys.push(k.clone());
        let n = match self.reversed {
            true => ItemNo(((LAST_PLACE - place) << IN_PLACE) | (LAST_IN - at)),
            false => ItemNo((place << IN_PLACE) | at),
        };
        Arc::make_mut(&mut self.nos).insert(k.clone(), n);
        n
    }
    pub fn get(&self, k: &K) -> Option<ItemNo> {
        (self.base.get(k).or_else(|| self.nos.get(k))).copied()
    }
    /// `n`'s place, and its place among that place's keys.
    pub fn place(&self, n: ItemNo) -> (usize, usize) {
        let (p, at) = (n.0 >> IN_PLACE, n.0 & LAST_IN);
        match self.reversed {
            true => ((LAST_PLACE - p) as usize, (LAST_IN - at) as usize),
            false => (p as usize, at as usize),
        }
    }
    pub fn key(&self, n: ItemNo) -> &K {
        let (p, at) = self.place(n);
        &self.keys[p][at]
    }
    /// One holding every key of `parts`, each under the number it has there: interners that
    /// numbered keys apart, each place's under that place alone (decision 735).
    pub fn merged(parts: &[&Interner<K>]) -> Interner<K> {
        let mut keys: Vec<Arc<Vec<K>>> = Vec::new();
        for part in parts {
            for (p, ks) in part.keys.iter().enumerate() {
                while keys.len() <= p {
                    keys.push(Arc::default());
                }
                let (long, short) = match ks.len() > keys[p].len() {
                    true => (ks, &keys[p]),
                    false => (&keys[p], ks),
                };
                assert!(
                    long[..short.len()] == short[..],
                    "internal error: place {p} numbers its keys two ways (decision 735)"
                );
                keys[p] = long.clone();
            }
        }
        let mut nos = std::collections::HashMap::new();
        for part in parts {
            nos.extend(
                part.base
                    .iter()
                    .chain(part.nos.iter())
                    .map(|(k, n)| (k.clone(), *n)),
            );
        }
        Interner {
            keys,
            base: Arc::new(nos),
            nos: Arc::default(),
            reversed: parts.first().is_some_and(|p| p.reversed),
        }
    }
    /// Every key, shared by each copy made from this one.
    pub fn frozen(self) -> Interner<K> {
        let Interner {
            keys,
            base,
            nos,
            reversed,
        } = self;
        let mut by = Arc::try_unwrap(base).unwrap_or_else(|b| (*b).clone());
        by.extend(Arc::try_unwrap(nos).unwrap_or_else(|n| (*n).clone()));
        Interner {
            keys,
            base: Arc::new(by),
            nos: Arc::default(),
            reversed,
        }
    }
}

/// An id that is an [`ItemNo`]: a fn's, a struct's, a trait's, a const's or a context's.
pub trait Numbered: Copy {
    fn no(self) -> ItemNo;
    fn of(n: ItemNo) -> Self;
}

#[cfg(test)]
mod tests {
    use super::Interner;

    /// A place's numbers are the same whatever the places before it hold, so a module's ids
    /// made alone are its ids in the whole; counted from the other end, each key keeps its own.
    #[test]
    fn a_places_numbers_are_the_same_whatever_the_others_hold() {
        for reversed in [false, true] {
            let fresh = || {
                if reversed {
                    Interner::reversed()
                } else {
                    Interner::default()
                }
            };
            let (mut alone, mut after) = (fresh(), fresh());
            after.intern(0, &"a");
            after.intern(0, &"b");
            for k in ["x", "y"] {
                assert_eq!(alone.intern(1, &k), after.intern(1, &k), "{k}");
            }
            let x = after.intern(1, &"x");
            assert_eq!((after.key(x), after.place(x)), (&"x", (1, 0)));
            assert_ne!(after.intern(0, &"a"), x);
        }
    }
}
