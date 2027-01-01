//! The table a `@memo(word)` fn keeps its results in: a `@memo_table(word)` struct with an
//! ordinary impl of `MemoTable` (R06.4.1).
//!
//! start: `MemoTable`, `MemoTable.get`, `MemoTable.set`
//! example: `var t = HashMap<Int, Int>(); MemoTable.set(mut t, 1, 2); MemoTable.get(t, 1) == Some(2)`

/// The table a `@memo(word)` fn keeps (R06.4.1): `get` answers a key it has kept and `set`
/// keeps one. A `@memo_table(word)` struct is one through an ordinary impl; `f.clear()` builds
/// a fresh table, so there is no third member.
///
/// example: `var t = HashMap<Int, Int>(); MemoTable.set(mut t, 3, 9); MemoTable.get(t, 3) == Some(9)`
@role(memo_table)
pub trait MemoTable<K, V>:
    /// The result kept for `k`, or `None` before `set` keeps one.
    ///
    /// cost: one lookup and a copy of the cached result on a hit
    /// example: `let t = HashMap<Int, Int>(); MemoTable.get(t, 5) == None`
    fn get(self, k: K) -> ?V
    /// Keeps `v` as the result for `k`.
    ///
    /// cost: one table update
    /// example: `var t = HashMap<Int, Int>(); MemoTable.set(mut t, 1, 4); MemoTable.set(mut t, 1, 7); MemoTable.get(t, 1) == Some(7)`
    fn set(mut self, k: K, var v: V)
