//! Where a thing is, so that an edit stays local (handbook/design/next/incremental.md): an item
//! by its path, never by a byte offset or by the order modules were loaded in, and a place
//! inside it relative to its start.
pub use cpl_diag::Span;
use std::collections::HashMap;
use std::hash::Hash;
use std::sync::Arc;

pub use cpl_diag::FileId;

/// A named library is resolved against the entry file's configuration.
/// Two open programs can use the same library name for different directories.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LibId {
    Std,
    Named { root: FileId, name: Arc<str> },
    Program(FileId),
}

impl LibId {
    /// The entry file whose configuration resolves this library, if any.
    pub fn root(&self) -> Option<&FileId> {
        match self {
            Self::Std => None,
            Self::Named { root, .. } | Self::Program(root) => Some(root),
        }
    }
}

/// A module path in its library. Keep the full dotted spelling used by
/// `ItemId`. Only repeated declarations of the same path affect `nth`,
/// so even incomplete editor input can address each declaration separately.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModRef {
    pub lib: LibId,
    pub path: Arc<str>,
    pub nth: u32,
}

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
cpl_persist::persist!(ItemId {
    module,
    name,
    nth,
    file
});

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

/// A node or non-trivia token inside an item: its preorder place in the item's tree, trivia
/// left out, so a comment or a blank line moves no id (check.md 3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);
cpl_persist::persist!(NodeId(n));

/// A node of an item's text, where a fact about that text is keyed: the item, and the node's
/// id under its root. A line added above the item moves no `NodeRef` (check.md 3).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeRef {
    pub item: ItemId,
    pub node: NodeId,
}
cpl_persist::persist!(NodeRef { item, node });

/// A place inside an item: a span counted from the item's start. Where the item itself is
/// in its file is the `spans` table's answer, the only thing a line added above it changes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SourceId {
    pub item: ItemId,
    pub span: Span,
}
cpl_persist::persist!(SourceId { item, span });

/// A declaration by where it is written: its item and its place among that item's
/// declarations of its kind (a struct's item holds its methods; `at` is the k-th of them).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemKey {
    pub item: ItemId,
    pub at: u32,
}

cpl_persist::persist!(ItemKey { item, at });

/// An item's identity across revisions: its module, its name, and a fn's parameter count,
/// which tells overloads apart. A method is named by its owner, then itself (`P.len`); a
/// top-level statement by its first statement's name or text hash, and `nth` tells apart the
/// statements with one key. A lookup key only, never a db key (editor/resolution.md §2a).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemPath {
    pub module: Arc<str>,
    pub name: Arc<str>,
    pub arity: Option<u32>,
    pub nth: u32,
}

impl ItemPath {
    pub fn new(module: &str, name: &str, arity: Option<u32>) -> ItemPath {
        ItemPath {
            module: module.into(),
            name: name.into(),
            arity,
            nth: 0,
        }
    }

    /// The `nth` top-level statement keyed `key` in `module`.
    pub fn statement(module: &str, key: &str, nth: u32) -> ItemPath {
        ItemPath {
            nth,
            ..ItemPath::new(module, key, None)
        }
    }
}

/// A declaration by paths and names only, so it outlives the revision whose ids resolved it
/// (editor/resolution.md §2a).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DeclKey {
    /// A fn, method, const, type or trait.
    Item(ItemPath),
    /// One name of a top-level `let`: each name of `let (a, b) = ..` is its own.
    TopValue {
        item: ItemPath,
        name: String,
    },
    /// `binder`: where the binder starts in its item's text.
    Local {
        item: ItemPath,
        name: String,
        binder: u32,
    },
    Param {
        fn_: ItemPath,
        name: String,
    },
    Field {
        owner: ItemPath,
        name: String,
    },
    Variant {
        owner: ItemPath,
        name: String,
    },
    /// A type parameter, of the item whose `<..>` writes it: a fn, or the struct, enum, trait,
    /// impl or alias a fn sits in or that declares it.
    Generic {
        item: ItemPath,
        name: String,
    },
    CtxField {
        ctx: ItemPath,
        name: String,
    },
    Label {
        item: ItemPath,
        name: String,
        binder: u32,
    },
    /// A body's own domain, by its binder: `N` of `domain N = ..` or `let (domain N, i) = ..`
    /// in a block.
    Domain {
        item: ItemPath,
        name: String,
        binder: u32,
    },
    /// A module, by its dotted name: `std.marks`.
    Module(Arc<str>),
    /// A library root, by name: `std`, or a root `cp.toml` names, as `lib` (R11.2.1). A root
    /// is no module: it holds modules and declares nothing a program can name through it.
    Root(Arc<str>),
    /// A decorator of the language's closed set, by name: `memo` of `@memo(array)` (R06.4).
    Decorator(Arc<str>),
    /// A domain a binding owns, by its owner and its path there: `Pre` of `t.Pre` for
    /// `let t = Rooted(..)` (R02.9.3). No declaration names it.
    Owned {
        owner: Box<DeclKey>,
        path: String,
    },
}

/// The number of a key: a hash of the key alone (`StableHasher`), so the same key has the same
/// number in any load, in an answer made alone or in a whole build, whatever was interned
/// before it (rustc's `DefPathHash` is the same idea). It has no order and no text; nothing is
/// kept by it, and two keys with one number are an internal error at `intern`
/// (contracts/02-declarations.md, "Ids").
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ItemNo(pub u64);
cpl_persist::persist!(ItemNo(hash));

impl ItemNo {
    /// `k`'s number under `salt`, unchecked: a caller that numbers without an [`Interner`]
    /// rejects two keys with one number itself.
    pub fn of_key<K: std::hash::Hash + ?Sized>(salt: u64, k: &K) -> ItemNo {
        let mut h = StableHasher::new(salt);
        k.hash(&mut h);
        ItemNo(std::hash::Hasher::finish(&h))
    }
}

/// A map keyed by numbers that are already hashes (`ItemNo`): the key is its own hash.
pub type NoMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<NoHasher>>;

/// Hashes a `u64` that is already a hash to itself; anything else as [`StableHasher`] does.
#[derive(Default)]
pub struct NoHasher(u64);

impl std::hash::Hasher for NoHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 ^= n;
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

/// FNV-1a over what a key's `Hash` writes, then a splitmix64 finish: the same for a key in
/// every run of one compiler build, unlike `std`'s randomly keyed hasher, and the same on every
/// target: integers hash as little-endian bytes and `usize`/`isize` as 64 bits, so a wasm32
/// build numbers a key as a 64-bit one does (std-artifact.md §5).
pub struct StableHasher(u64);

impl StableHasher {
    pub fn new(salt: u64) -> StableHasher {
        StableHasher(0xcbf2_9ce4_8422_2325 ^ salt)
    }
}

impl std::hash::Hasher for StableHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }
    fn write_u16(&mut self, n: u16) {
        self.write(&n.to_le_bytes());
    }
    fn write_u32(&mut self, n: u32) {
        self.write(&n.to_le_bytes());
    }
    fn write_u64(&mut self, n: u64) {
        self.write(&n.to_le_bytes());
    }
    fn write_u128(&mut self, n: u128) {
        self.write(&n.to_le_bytes());
    }
    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
    fn write_i16(&mut self, n: i16) {
        self.write_u16(n as u16);
    }
    fn write_i32(&mut self, n: i32) {
        self.write_u32(n as u32);
    }
    fn write_i64(&mut self, n: i64) {
        self.write_u64(n as u64);
    }
    fn write_i128(&mut self, n: i128) {
        self.write_u128(n as u128);
    }
    fn write_isize(&mut self, n: isize) {
        self.write_i64(n as i64);
    }
    fn finish(&self) -> u64 {
        let mut z = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

/// Each key under its number, and back. A copy shares the keys seen before it was made
/// (std's), and adds its own apart.
#[derive(Clone)]
pub struct Interner<K> {
    base: Arc<NoMap<ItemNo, K>>,
    keys: Arc<NoMap<ItemNo, K>>,
    nos: Arc<HashMap<K, ItemNo>>,
    base_nos: Arc<HashMap<K, ItemNo>>,
    /// Mixed into every number: a test that numbers read nothing renumbers with another.
    salt: u64,
}

impl<K> Default for Interner<K> {
    fn default() -> Self {
        Interner {
            base: Arc::default(),
            keys: Arc::default(),
            nos: Arc::default(),
            base_nos: Arc::default(),
            salt: 0,
        }
    }
}

impl<K: Clone + Eq + std::hash::Hash> PartialEq for Interner<K> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.all().all(|(n, k)| other.find(n) == Some(k))
    }
}

impl<K: Clone + Eq + std::hash::Hash> Interner<K> {
    /// One whose numbers are all others: a test's renumbering.
    /// The salt its numbers are hashed with.
    pub fn salt(&self) -> u64 {
        self.salt
    }
    pub fn salted(salt: u64) -> Self {
        Interner {
            salt,
            ..Interner::default()
        }
    }
    pub fn len(&self) -> usize {
        self.base.len() + self.keys.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn all(&self) -> impl Iterator<Item = (ItemNo, &K)> {
        self.base
            .iter()
            .chain(self.keys.iter())
            .map(|(n, k)| (*n, k))
    }
    fn find(&self, n: ItemNo) -> Option<&K> {
        self.keys.get(&n).or_else(|| self.base.get(&n))
    }
    /// `k`'s number.
    pub fn intern(&mut self, k: &K) -> ItemNo {
        if let Some(n) = self.get(k) {
            return n;
        }
        let n = ItemNo::of_key(self.salt, k);
        assert!(
            self.find(n).is_none(),
            "internal error: two keys hash to {n:?}"
        );
        Arc::make_mut(&mut self.keys).insert(n, k.clone());
        Arc::make_mut(&mut self.nos).insert(k.clone(), n);
        n
    }
    pub fn get(&self, k: &K) -> Option<ItemNo> {
        (self.base_nos.get(k).or_else(|| self.nos.get(k))).copied()
    }
    /// Whether every number has the same key in both: true when they share their base and
    /// added the same keys to it (a number in the base is never added again).
    pub fn same_keys(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.base, &other.base) && self.keys == other.keys
    }
    /// `n`'s key, if this interner has one.
    pub fn get_key(&self, n: ItemNo) -> Option<&K> {
        self.find(n)
    }
    pub fn key(&self, n: ItemNo) -> &K {
        match self.keys.get(&n) {
            Some(k) => k,
            None => &self.base[&n],
        }
    }
    /// Every key, shared by each copy made from this one. Interning already checked
    /// that the two layers have disjoint keys and numbers.
    pub fn frozen(self) -> Interner<K> {
        let mut base = self.base;
        let mut base_nos = self.base_nos;
        if base.is_empty() {
            base = self.keys;
            base_nos = self.nos;
        } else if !self.keys.is_empty() {
            Arc::make_mut(&mut base).extend(Arc::unwrap_or_clone(self.keys));
            Arc::make_mut(&mut base_nos).extend(Arc::unwrap_or_clone(self.nos));
        }
        Interner {
            base,
            base_nos,
            salt: self.salt,
            ..Interner::default()
        }
    }
}

/// An id that is an [`ItemNo`]: a fn's, a struct's, a trait's, a const's or a context's.
pub trait Numbered: Copy {
    fn no(self) -> ItemNo;
    fn of(n: ItemNo) -> Self;
}

/// The module name of the user's program file.
pub const PROGRAM: &str = "program";

#[cfg(test)]
mod tests {
    use super::Interner;

    /// A key's number is the same whatever else was interned before it, so an answer made
    /// alone names a key as the whole build does; another salt renumbers every key.
    #[test]
    fn a_keys_number_is_the_same_whatever_else_is_interned() {
        let (mut alone, mut after) = (Interner::default(), Interner::default());
        after.intern(&"a");
        after.intern(&"b");
        for k in ["x", "y"] {
            assert_eq!(alone.intern(&k), after.intern(&k), "{k}");
        }
        let x = after.intern(&"x");
        assert_eq!(after.key(x), &"x");
        assert_ne!(after.intern(&"a"), x);
        assert_ne!(Interner::salted(1).intern(&"x"), x);
    }

    #[test]
    fn freezing_an_extension_preserves_both_directions_and_the_salt() {
        let mut ids = Interner::salted(7);
        let x = ids.intern(&"x");
        let base = ids.frozen();
        let mut next = base.clone();
        let y = next.intern(&"y");
        let mut frozen = next.frozen();
        assert_eq!(base.get(&"y"), None);
        assert_eq!(frozen.len(), 2);
        for (name, id) in [("x", x), ("y", y)] {
            assert_eq!(frozen.get(&name), Some(id));
            assert_eq!(frozen.key(id), &name);
        }
        assert_eq!(frozen.intern(&"z"), Interner::salted(7).intern(&"z"));
    }
}
