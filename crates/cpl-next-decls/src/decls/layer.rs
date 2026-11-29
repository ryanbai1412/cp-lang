//! An arena a program's declarations extend without copying std's: std's entries are shared, and
//! one the program changes is copied the first time it does. A copy of a layer shares its
//! entries too, until one of the two writes them.
use cpl_next_ir::ids::{Interner, ItemId, ItemKey, ItemNo, Numbered};
use std::collections::HashMap;
use std::ops::{Index, IndexMut};
use std::sync::Arc;

pub struct Layer<T> {
    base: Arc<Vec<T>>,
    changed: HashMap<usize, T>,
    added: Arc<Vec<T>>,
}

impl<T> Default for Layer<T> {
    fn default() -> Self {
        Layer {
            base: Arc::new(Vec::new()),
            changed: HashMap::new(),
            added: Arc::new(Vec::new()),
        }
    }
}

impl<T: Clone> Clone for Layer<T> {
    fn clone(&self) -> Self {
        Layer {
            base: self.base.clone(),
            changed: self.changed.clone(),
            added: self.added.clone(),
        }
    }
}

/// Equal entries in the same order: what a layer holds, however it is split into std's and
/// the program's.
impl<T: PartialEq> PartialEq for Layer<T> {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}

impl<T> Layer<T> {
    pub fn len(&self) -> usize {
        self.base.len() + self.added.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn push(&mut self, t: T)
    where
        T: Clone,
    {
        Arc::make_mut(&mut self.added).push(t);
    }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> + ExactSizeIterator + Clone {
        (0..self.len()).map(move |i| &self[i])
    }
    /// Every entry, shared by each layer made from this one.
    pub fn frozen(self) -> Layer<T>
    where
        T: Clone,
    {
        let Layer {
            base,
            mut changed,
            added,
        } = self;
        let take = |v: Arc<Vec<T>>| Arc::try_unwrap(v).unwrap_or_else(|v| (*v).clone());
        let mut all = take(base);
        for (i, t) in changed.drain() {
            all[i] = t;
        }
        all.extend(take(added));
        Layer {
            base: Arc::new(all),
            changed: HashMap::new(),
            added: Arc::new(Vec::new()),
        }
    }
}

impl<T> Index<usize> for Layer<T> {
    type Output = T;
    fn index(&self, i: usize) -> &T {
        match i.checked_sub(self.base.len()) {
            Some(k) => &self.added[k],
            None if self.changed.is_empty() => &self.base[i],
            None => self.changed.get(&i).unwrap_or(&self.base[i]),
        }
    }
}

impl<T: Clone> IndexMut<usize> for Layer<T> {
    fn index_mut(&mut self, i: usize) -> &mut T {
        match i.checked_sub(self.base.len()) {
            Some(k) => &mut Arc::make_mut(&mut self.added)[k],
            None => {
                let base = &self.base;
                self.changed.entry(i).or_insert_with(|| base[i].clone())
            }
        }
    }
}

impl<T> FromIterator<T> for Layer<T> {
    fn from_iter<I: IntoIterator<Item = T>>(it: I) -> Self {
        Layer {
            base: Arc::new(Vec::new()),
            changed: HashMap::new(),
            added: Arc::new(it.into_iter().collect()),
        }
    }
}

/// Declarations of one kind, in the order they were built, each under the id its [`ItemKey`]
/// is interned as. The id finds the row; the order of the rows, never the ids', is what a
/// reader walks.
pub struct Keyed<I, T> {
    rows: Layer<T>,
    /// Each row's number.
    nos: Layer<u32>,
    ids: Interner<ItemKey>,
    /// The layer's modules: the place of each is what its keys are numbered under.
    places: Arc<[String]>,
    /// Each number's row, by its place and its place in it; `u32::MAX` for one with no row yet.
    pos: Vec<Arc<Vec<u32>>>,
    /// How many rows each item has: the next one's `at`.
    ats: Arc<HashMap<ItemId, u32>>,
    id: std::marker::PhantomData<I>,
}

impl<I, T> Default for Keyed<I, T> {
    fn default() -> Self {
        Keyed {
            rows: Layer::default(),
            nos: Layer::default(),
            ids: Interner::default(),
            places: Arc::default(),
            pos: Vec::new(),
            ats: Arc::default(),
            id: std::marker::PhantomData,
        }
    }
}

impl<I, T: Clone> Clone for Keyed<I, T> {
    fn clone(&self) -> Self {
        Keyed {
            rows: self.rows.clone(),
            nos: self.nos.clone(),
            ids: self.ids.clone(),
            places: self.places.clone(),
            pos: self.pos.clone(),
            ats: self.ats.clone(),
            id: std::marker::PhantomData,
        }
    }
}

/// The same rows under the same keys, in the same order, whatever their numbers.
impl<I: Numbered, T: PartialEq> PartialEq for Keyed<I, T> {
    fn eq(&self, other: &Self) -> bool {
        self.rows == other.rows && self.keys().eq(other.keys())
    }
}

impl<I: Numbered, T> Keyed<I, T> {
    /// None yet; `reversed`, every number counted from the other end (a test's renumbering).
    pub fn counted(reversed: bool) -> Self {
        Keyed {
            ids: if reversed {
                Interner::reversed()
            } else {
                Interner::default()
            },
            ..Keyed::default()
        }
    }
    /// Numbers each module's keys under its place in `modules`.
    pub fn place(&mut self, modules: &[String]) {
        self.places = modules.into();
    }
    fn place_of(&self, k: &ItemKey) -> u32 {
        let p = self.places.iter().position(|m| **m == *k.item.module);
        assert!(p.is_some(), "{k:?} is in no module of the layer");
        p.unwrap_or(0) as u32
    }
    pub fn len(&self) -> usize {
        self.rows.len()
    }
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
    /// The key the next row `item` writes is pushed under.
    pub fn next_key(&self, item: &ItemId) -> ItemKey {
        ItemKey {
            item: item.clone(),
            at: self.ats.get(item).copied().unwrap_or(0),
        }
    }
    /// The id the next row `item` writes will have once pushed.
    pub fn next_id(&mut self, item: &ItemId) -> I {
        let k = self.next_key(item);
        let p = self.place_of(&k);
        I::of(self.ids.intern(p, &k))
    }
    pub fn key(&self, i: I) -> &ItemKey {
        self.ids.key(i.no())
    }
    pub fn push(&mut self, item: &ItemId, t: T) -> I
    where
        T: Clone,
    {
        let k = self.next_key(item);
        *Arc::make_mut(&mut self.ats)
            .entry(item.clone())
            .or_default() += 1;
        let n = self.ids.intern(self.place_of(&k), &k);
        let (p, l) = self.ids.place(n);
        while self.pos.len() <= p {
            self.pos.push(Arc::default());
        }
        let pos = Arc::make_mut(&mut self.pos[p]);
        while pos.len() <= l {
            pos.push(u32::MAX);
        }
        assert_eq!(pos[l], u32::MAX, "a second row at {k:?}");
        pos[l] = self.rows.len() as u32;
        self.nos.push(n.0);
        self.rows.push(t);
        I::of(n)
    }
    /// The rows, in the order they were built.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> + ExactSizeIterator + Clone {
        self.rows.iter()
    }
    /// Each row's id, in the order the rows were built.
    pub fn ids(&self) -> impl DoubleEndedIterator<Item = I> + ExactSizeIterator + Clone + '_ {
        self.nos.iter().map(|&n| I::of(ItemNo(n)))
    }
    /// Each row's key, in the order the rows were built.
    pub fn keys(&self) -> impl Iterator<Item = &ItemKey> + '_ {
        self.nos.iter().map(|&n| self.ids.key(ItemNo(n)))
    }
    pub fn frozen(self) -> Keyed<I, T>
    where
        T: Clone,
    {
        Keyed {
            rows: self.rows.frozen(),
            nos: self.nos.frozen(),
            ids: self.ids.frozen(),
            places: self.places,
            pos: self.pos,
            ats: self.ats,
            id: std::marker::PhantomData,
        }
    }
    /// The rows ordered by their module's place, each module's kept in the order they were
    /// built: the order modules built apart and merged give too (decision 735).
    pub fn by_place(self) -> Keyed<I, T>
    where
        T: Clone,
    {
        let place = |r: usize| self.ids.place(ItemNo(self.nos[r])).0;
        let mut order: Vec<usize> = (0..self.rows.len()).collect();
        order.sort_by_key(|&r| place(r));
        let rows = order.iter().map(|&r| self.rows[r].clone()).collect();
        let nos: Layer<u32> = order.iter().map(|&r| self.nos[r]).collect();
        let mut pos = self.pos.clone();
        for (r, &n) in nos.iter().enumerate() {
            let (p, l) = self.ids.place(ItemNo(n));
            Arc::make_mut(&mut pos[p])[l] = r as u32;
        }
        Keyed {
            rows,
            nos,
            pos,
            ..self
        }
    }
    /// Every row of `parts`, each once under its number, in the order of the first part that
    /// has it, then by place (decision 735). The parts number one layer's modules apart.
    pub fn merged(parts: &[&Keyed<I, T>]) -> Keyed<I, T>
    where
        T: Clone,
    {
        let ids = Interner::merged(&parts.iter().map(|p| &p.ids).collect::<Vec<_>>());
        let mut seen = std::collections::HashSet::new();
        let (mut rows, mut nos) = (Vec::new(), Vec::new());
        let mut ats: HashMap<ItemId, u32> = HashMap::new();
        for part in parts {
            for (r, &n) in part.nos.iter().enumerate() {
                if seen.insert(n) {
                    rows.push(part.rows[r].clone());
                    nos.push(n);
                }
            }
            for (item, &at) in part.ats.iter() {
                let had = ats.entry(item.clone()).or_default();
                *had = (*had).max(at);
            }
        }
        let mut pos: Vec<Arc<Vec<u32>>> = Vec::new();
        for (r, &n) in nos.iter().enumerate() {
            let (p, l) = ids.place(ItemNo(n));
            while pos.len() <= p {
                pos.push(Arc::default());
            }
            let at = Arc::make_mut(&mut pos[p]);
            while at.len() <= l {
                at.push(u32::MAX);
            }
            at[l] = r as u32;
        }
        Keyed {
            rows: rows.into_iter().collect(),
            nos: nos.into_iter().collect(),
            ids,
            places: parts
                .first()
                .map_or_else(Arc::default, |p| p.places.clone()),
            pos,
            ats: Arc::new(ats),
            id: std::marker::PhantomData,
        }
        .by_place()
    }
    /// The id of the `r`-th row built.
    pub fn id_at(&self, r: usize) -> I {
        I::of(ItemNo(self.nos[r]))
    }
    /// Which row `i`'s is, in the order they were built.
    pub fn row_of(&self, i: I) -> usize {
        self.row(i)
    }
    fn row(&self, i: I) -> usize {
        let (p, l) = self.ids.place(i.no());
        let p = (self.pos.get(p).and_then(|v| v.get(l)))
            .copied()
            .unwrap_or(u32::MAX);
        assert_ne!(p, u32::MAX, "{:?} has no row", self.ids.key(i.no()));
        p as usize
    }
}

impl<I: Numbered, T> Index<I> for Keyed<I, T> {
    type Output = T;
    fn index(&self, i: I) -> &T {
        &self.rows[self.row(i)]
    }
}

impl<I: Numbered, T: Clone> IndexMut<I> for Keyed<I, T> {
    fn index_mut(&mut self, i: I) -> &mut T {
        let r = self.row(i);
        &mut self.rows[r]
    }
}

impl<I: Numbered, T> Index<&I> for Keyed<I, T> {
    type Output = T;
    fn index(&self, i: &I) -> &T {
        &self[*i]
    }
}

impl<I: Numbered, T: Clone> IndexMut<&I> for Keyed<I, T> {
    fn index_mut(&mut self, i: &I) -> &mut T {
        &mut self[*i]
    }
}

/// The ids decls numbers itself; the IR's own are numbered in `cpl_next_ir::ty`.
macro_rules! numbered {
    ($($t:ident),*) => {$(
        impl Numbered for super::$t {
            fn no(self) -> ItemNo {
                self.0
            }
            fn of(n: ItemNo) -> Self {
                super::$t(n)
            }
        }
    )*};
}
numbered!(ConstId, ContextId, ImplId, AliasId);
