//! An arena a program's declarations extend without copying std's: std's entries are shared, and
//! one the program changes is copied the first time it does. A copy of a layer shares its
//! entries too, until one of the two writes them.
use cpl_base::ids::{Interner, ItemId, ItemKey, ItemNo, NoMap, Numbered};
use std::collections::HashMap;
use std::ops::{Index, IndexMut};
use std::sync::Arc;

pub struct Layer<T> {
    /// Entries shared with the layers this one was made over, in order.
    segs: Arc<Vec<Arc<Vec<T>>>>,
    /// Where each of `segs` starts.
    starts: Arc<Vec<usize>>,
    /// How many entries `segs` hold.
    shared: usize,
    changed: HashMap<usize, T>,
    added: Arc<Vec<T>>,
}

impl<T> Default for Layer<T> {
    fn default() -> Self {
        Layer::over(Vec::new())
    }
}

impl<T: Clone> Clone for Layer<T> {
    fn clone(&self) -> Self {
        Layer {
            segs: self.segs.clone(),
            starts: self.starts.clone(),
            shared: self.shared,
            changed: self.changed.clone(),
            added: self.added.clone(),
        }
    }
}

/// Equal entries in the same order: what a layer holds, however it is split into std's and
/// the program's.
/// Two layers over the same base differ only where one changed it or past it, so only those
/// entries are compared.
impl<T: PartialEq> PartialEq for Layer<T> {
    fn eq(&self, other: &Self) -> bool {
        if self.len() != other.len() {
            return false;
        }
        let same_base = Arc::ptr_eq(&self.segs, &other.segs)
            || (self.segs.len() == other.segs.len()
                && self
                    .segs
                    .iter()
                    .zip(other.segs.iter())
                    .all(|(a, b)| Arc::ptr_eq(a, b)));
        if !same_base {
            return self.iter().eq(other.iter());
        }
        (self.changed.keys().chain(other.changed.keys())).all(|&i| self[i] == other[i])
            && (Arc::ptr_eq(&self.added, &other.added) || self.added == other.added)
    }
}

/// Entry `i` of `segs`, which start at `starts`.
fn at<'a, T>(segs: &'a [Arc<Vec<T>>], starts: &[usize], i: usize) -> &'a T {
    if let [one] = segs {
        return &one[i];
    }
    let k = starts.partition_point(|&s| s <= i) - 1;
    &segs[k][i - starts[k]]
}

impl<T> Layer<T> {
    /// A layer whose entries are `segs`', shared, in order.
    pub fn over(segs: Vec<Arc<Vec<T>>>) -> Layer<T> {
        let mut starts = Vec::with_capacity(segs.len());
        let mut shared = 0;
        for s in &segs {
            starts.push(shared);
            shared += s.len();
        }
        Layer {
            segs: Arc::new(segs),
            starts: Arc::new(starts),
            shared,
            changed: HashMap::new(),
            added: Arc::new(Vec::new()),
        }
    }
    pub fn len(&self) -> usize {
        self.shared + self.added.len()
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
    /// The shared arena entry `i` is in, and where in it, when no change of this layer's hides
    /// it: what a layer made of several others can share instead of copying.
    pub fn locate(&self, i: usize) -> Option<(&Arc<Vec<T>>, usize)> {
        if let Some(k) = i.checked_sub(self.shared) {
            return Some((&self.added, k));
        }
        if self.changed.contains_key(&i) {
            return None;
        }
        let k = self.starts.partition_point(|&s| s <= i) - 1;
        Some((&self.segs[k], i - self.starts[k]))
    }
    /// Every entry, shared by each layer made from this one.
    pub fn frozen(self) -> Layer<T>
    where
        T: Clone,
    {
        let Layer {
            segs,
            mut changed,
            added,
            ..
        } = self;
        let take = |v: Arc<Vec<T>>| Arc::try_unwrap(v).unwrap_or_else(|v| (*v).clone());
        let segs = Arc::try_unwrap(segs).unwrap_or_else(|s| (*s).clone());
        let mut all = match <[_; 1]>::try_from(segs) {
            Ok([one]) => take(one),
            Err(segs) => segs.iter().flat_map(|s| s.iter().cloned()).collect(),
        };
        for (i, t) in changed.drain() {
            all[i] = t;
        }
        all.extend(take(added));
        Layer::over(vec![Arc::new(all)])
    }
}

impl<T> Index<usize> for Layer<T> {
    type Output = T;
    fn index(&self, i: usize) -> &T {
        match i.checked_sub(self.shared) {
            Some(k) => &self.added[k],
            None if self.changed.is_empty() => at(&self.segs, &self.starts, i),
            None => self
                .changed
                .get(&i)
                .unwrap_or_else(|| at(&self.segs, &self.starts, i)),
        }
    }
}

impl<T: Clone> IndexMut<usize> for Layer<T> {
    fn index_mut(&mut self, i: usize) -> &mut T {
        match i.checked_sub(self.shared) {
            Some(k) => &mut Arc::make_mut(&mut self.added)[k],
            None => {
                let (segs, starts) = (&self.segs, &self.starts);
                self.changed
                    .entry(i)
                    .or_insert_with(|| at(segs, starts, i).clone())
            }
        }
    }
}

impl<T> FromIterator<T> for Layer<T> {
    fn from_iter<I: IntoIterator<Item = T>>(it: I) -> Self {
        Layer {
            added: Arc::new(it.into_iter().collect()),
            ..Layer::over(Vec::new())
        }
    }
}

/// Declarations of one kind, in the order they were built, each under the id its [`ItemKey`]
/// is interned as. The id finds the row; the order of the rows, never the ids', is what a
/// reader walks.
pub struct Keyed<I, T> {
    rows: Layer<T>,
    /// Each row's slot in `rows`, when `by_place` or `merged` ordered the rows without moving
    /// them; else the row's own place.
    perm: Option<Arc<Vec<u32>>>,
    /// Each row's number.
    nos: Layer<u64>,
    ids: Interner<ItemKey>,
    /// The layer's modules, in the order `by_place` puts their rows.
    places: Arc<[String]>,
    /// Each number's row.
    pos: Arc<NoMap<u64, u32>>,
    /// How many rows each item has: the next one's `at`.
    ats: Arc<HashMap<ItemId, u32>>,
    id: std::marker::PhantomData<I>,
}

impl<I, T> Default for Keyed<I, T> {
    fn default() -> Self {
        Keyed {
            rows: Layer::default(),
            perm: None,
            nos: Layer::default(),
            ids: Interner::default(),
            places: Arc::default(),
            pos: Arc::default(),
            ats: Arc::default(),
            id: std::marker::PhantomData,
        }
    }
}

impl<I, T: Clone> Clone for Keyed<I, T> {
    fn clone(&self) -> Self {
        Keyed {
            rows: self.rows.clone(),
            perm: self.perm.clone(),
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
        let same_order = match (&self.perm, &other.perm) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, Some(_)) | (Some(_), None) => false,
        };
        let rows = (same_order && self.rows == other.rows) || self.iter().eq(other.iter());
        rows && ((self.nos == other.nos && self.ids.same_keys(&other.ids))
            || self.keys().eq(other.keys()))
    }
}

impl<I: Numbered, T> Keyed<I, T> {
    /// None yet; `salt`, every number another (a test's renumbering).
    pub fn counted(salt: u64) -> Self {
        Keyed {
            ids: Interner::salted(salt),
            ..Keyed::default()
        }
    }
    /// The salt its ids are hashed with.
    pub fn salt(&self) -> u64 {
        self.ids.salt()
    }
    /// The layer's modules, in the order `by_place` puts their rows.
    pub fn place(&mut self, modules: &[String]) {
        self.places = modules.into();
    }
    fn place_of(&self, k: &ItemKey) -> u32 {
        let p = self.places.iter().position(|m| **m == *k.item.module);
        assert!(p.is_some(), "{k:?} is in no module of the layer");
        p.unwrap_or(0) as u32
    }
    /// How many rows: the arenas `rows` shares may hold more.
    pub fn len(&self) -> usize {
        self.nos.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nos.is_empty()
    }
    /// The key the next row `item` writes is pushed under.
    pub fn next_key(&self, item: &ItemId) -> ItemKey {
        ItemKey {
            item: item.clone(),
            at: self.ats.get(item).copied().unwrap_or(0),
        }
    }
    /// The id row `at` of `item` has, pushed or not: its key's number.
    pub fn key_id(&self, item: &ItemId, at: u32) -> I {
        let k = ItemKey {
            item: item.clone(),
            at,
        };
        I::of(
            self.ids
                .get(&k)
                .unwrap_or_else(|| ItemNo::of_key(self.ids.salt(), &k)),
        )
    }
    /// The id the next row `item` writes will have once pushed.
    pub fn next_id(&mut self, item: &ItemId) -> I {
        let k = self.next_key(item);
        I::of(self.ids.intern(&k))
    }
    /// Item number `no`'s key, when this table numbered it.
    pub fn key_of(&self, no: ItemNo) -> Option<&ItemKey> {
        self.ids.get_key(no)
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
        let n = self.ids.intern(&k);
        let row = self.len() as u32;
        let had = Arc::make_mut(&mut self.pos).insert(n.0, row);
        assert!(had.is_none(), "a second row at {k:?}");
        if let Some(p) = &mut self.perm {
            Arc::make_mut(p).push(self.rows.len() as u32);
        }
        self.nos.push(n.0);
        self.rows.push(t);
        I::of(n)
    }
    /// The rows, in the order they were built.
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &T> + ExactSizeIterator + Clone {
        (0..self.len()).map(move |r| &self.rows[self.slot(r)])
    }
    fn slot(&self, r: usize) -> usize {
        match &self.perm {
            None => r,
            Some(p) => p[r] as usize,
        }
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
        let rows = match self.perm {
            None => self.rows.frozen(),
            Some(_) => self.iter().cloned().collect::<Layer<T>>().frozen(),
        };
        Keyed {
            rows,
            perm: None,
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
        let place = |r: usize| self.place_of(self.ids.key(ItemNo(self.nos[r])));
        let mut order: Vec<usize> = (0..self.len()).collect();
        order.sort_by_key(|&r| place(r));
        let perm = Some(Arc::new(
            order.iter().map(|&r| self.slot(r) as u32).collect(),
        ));
        let nos: Layer<u64> = order.iter().map(|&r| self.nos[r]).collect();
        let pos = Arc::new(
            nos.iter()
                .enumerate()
                .map(|(r, &n)| (n, r as u32))
                .collect(),
        );
        Keyed {
            perm,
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
        let mut nos = Vec::new();
        // Each row's slot: in a part's arena, shared, or (`Err`) in `extra`, copied.
        let mut slots: Vec<Result<usize, usize>> = Vec::new();
        let (mut segs, mut extra) = (Vec::new(), Vec::new());
        let mut starts: HashMap<*const Vec<T>, usize> = HashMap::new();
        let mut shared = 0;
        let mut ats: HashMap<ItemId, u32> = HashMap::new();
        for part in parts {
            for (r, &n) in part.nos.iter().enumerate() {
                if !seen.insert(n) {
                    continue;
                }
                nos.push(n);
                let s = part.slot(r);
                slots.push(match part.rows.locate(s) {
                    Some((seg, off)) => {
                        let start = *starts.entry(Arc::as_ptr(seg)).or_insert_with(|| {
                            segs.push(seg.clone());
                            shared += seg.len();
                            shared - seg.len()
                        });
                        Ok(start + off)
                    }
                    None => {
                        extra.push(part.rows[s].clone());
                        Err(extra.len() - 1)
                    }
                });
            }
            for (item, &at) in part.ats.iter() {
                let had = ats.entry(item.clone()).or_default();
                *had = (*had).max(at);
            }
        }
        let perm = slots
            .iter()
            .map(|s| match *s {
                Ok(at) => at as u32,
                Err(k) => (shared + k) as u32,
            })
            .collect();
        if !extra.is_empty() {
            segs.push(Arc::new(extra));
        }
        let pos = Arc::new(
            nos.iter()
                .enumerate()
                .map(|(r, &n)| (n, r as u32))
                .collect(),
        );
        Keyed {
            rows: Layer::over(segs),
            perm: Some(Arc::new(perm)),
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
    /// Whether `i` has a row here: an id kept from an earlier `decls` may not.
    pub fn has(&self, i: I) -> bool {
        self.pos.contains_key(&i.no().0)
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
        match self.pos.get(&i.no().0) {
            Some(&r) => r as usize,
            None => panic!("{:?} has no row", self.ids.get_key(i.no())),
        }
    }
}

impl<I: Numbered, T> Index<I> for Keyed<I, T> {
    type Output = T;
    fn index(&self, i: I) -> &T {
        &self.rows[self.slot(self.row(i))]
    }
}

impl<I: Numbered, T: Clone> IndexMut<I> for Keyed<I, T> {
    fn index_mut(&mut self, i: I) -> &mut T {
        let r = self.slot(self.row(i));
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

/// The ids decls numbers itself; the IR's own are numbered in `cpl_ty::ty`.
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
numbered!(ConstId, ContextId, AliasId);

#[cfg(test)]
mod tests {
    use super::Layer;

    fn over_one_base() -> (Layer<u32>, Layer<u32>) {
        let base: Layer<u32> = (0..100).collect::<Layer<u32>>().frozen();
        (base.clone(), base)
    }

    #[test]
    fn layers_over_one_base_compare_what_they_changed_and_added() {
        let (mut a, mut b) = over_one_base();
        assert!(a == b);
        a[7] = 70;
        assert!(a != b);
        b[7] = 70;
        assert!(a == b);
        a[9] = 9;
        assert!(a == b, "a write of the same value is no change");
        b.push(1);
        assert!(a != b);
        a.push(1);
        assert!(a == b);
        a.push(2);
        b.push(3);
        assert!(a != b);
    }

    #[test]
    fn layers_over_other_bases_compare_every_entry() {
        let a: Layer<u32> = (0..10).collect::<Layer<u32>>().frozen();
        let mut b: Layer<u32> = (0..9).collect::<Layer<u32>>().frozen();
        b.push(9);
        assert!(a == b);
        b[3] = 0;
        assert!(a != b);
    }

    /// Merging parts that share their arenas copies no row: the merge keeps every row once,
    /// in place order then build order, and a write to it leaves the parts as they were.
    #[test]
    fn a_merge_shares_its_parts_rows_in_place_order() {
        use super::Keyed;
        use crate::decls::FnId;
        use cpl_base::ids::{FileId, ItemId};
        let item = |m: &str, n: &str| ItemId {
            name: n.into(),
            ..ItemId::file(FileId::new(&format!("{m}.cp")), m.into())
        };
        let places = ["a".to_string(), "b".to_string()];
        let mut a: Keyed<FnId, u32> = Keyed::counted(0);
        a.place(&places);
        a.push(&item("b", "y"), 2);
        a.push(&item("a", "x"), 1);
        let a = a.by_place();
        let mut b = a.clone();
        b.push(&item("a", "z"), 3);
        let m = Keyed::merged(&[&b, &a]);
        assert_eq!(m.iter().copied().collect::<Vec<_>>(), [1, 3, 2]);
        let mut w = m.clone();
        let x = w.ids().next().unwrap();
        w[x] = 10;
        assert_eq!(w.iter().copied().collect::<Vec<_>>(), [10, 3, 2]);
        assert_eq!(m.iter().copied().collect::<Vec<_>>(), [1, 3, 2]);
        assert!(m == Keyed::merged(&[&a, &b]));
        assert_eq!(w.frozen().iter().copied().collect::<Vec<_>>(), [10, 3, 2]);
    }
}
