//! Interval partition map (ODT / Chtholly tree): `IntervalMap<D, T>`; merge overlapping intervals.
//!
//! start: `IntervalMap`, `IntervalSet`, `SparseIntervalMap`, `SparseIntervalSet`
//! example: `var m = IntervalMap<0..10, Int>(0); m.assign(2..5, 1); m.runs == 3`

use std.rand.{Rng}
use std.range.{ends}
use std.seq.{Seq, entry_val}

impl<D: Ordered, T: Clone> Seq<(range: Range<D>, val: T)> for IntervalMap<D, T>:
    /// Every maximal run with its value.
    ///
    /// cost: \(O(1)\) per run
    /// empty: `IntervalMap<0..0, Int>(0).each().map(p => p.val).collect() == []`
    /// order: ascending positions
    /// traps: never
    /// example: `IntervalMap.from([1, 1, 2]).each().map(p => p.val).collect() == [1, 2]`
    fn iter(self) -> yields lends(self) (range: Range<D>, val: T):
        for (lo, seg) in segs.items:
            yield (range: D.nth(lo).l..D.nth(seg.hi - 1).r, val: seg.val)

/// A total partition of domain `D` into maximal contiguous half-open runs,
/// each carrying a value of type `T`.
/// Adjacent runs always have distinct values (`==` runs coalesce automatically).
/// `new` is \(O(1)\); `from` is \(O(D.count)\); `at`, `run_at`, and `assign_point` are
/// \(O(\log \mathit{runs})\); `assign` is amortized \(O((1 + \mathit{overwritten}) \log \mathit{runs})\);
/// `each` is \(O(\mathit{runs})\); `runs` is \(O(1)\).
///
/// example: `IntervalMap<0..8, Int>(7).runs == 1`
pub struct IntervalMap<D: Ordered, T: Clone>:
    segs: Map<Int, (hi: Int, val: T)>

    /// A map that gives every position of `D` the value `init`: one run, or None when `D` is empty.
    ///
    /// cost: \(O(1)\)
    /// empty: `IntervalMap<0..0, Int>(0).runs == 0`
    /// traps: never
    /// example: `IntervalMap<0..5, Int>(0).runs == 1`
    pub fn new(var init: T) -> IntervalMap<D, T>:
        var m = Map<Int, (hi: Int, val: T)>()
        if D.count > 0: m[0] = (hi: D.count, val: init)
        IntervalMap(m)

    /// The map holding `a[i]` at every position `i`, stored as maximal runs of equal values.
    ///
    /// cost: \(O(\lvert D \rvert)\)
    /// empty: `IntervalMap.from([0] i => i).runs == 0`
    /// order: positions keep the domain `D` of `a`
    /// traps: never
    /// example: `IntervalMap.from([1, 1, 2]).runs == 2`
    pub fn from(a: [D]T) -> IntervalMap<D, T> where T: Eq:
        var m = Map<Int, (hi: Int, val: T)>()
        if D.count == 0: return IntervalMap(m)
        var lo = 0
        var cur = a[D.nth(0)].clone()
        for idx in 1..D.count:
            let v = a[D.nth(idx)]
            if v != cur:
                m[lo] = (hi: idx, val: cur)
                lo = idx
                cur = v.clone()
        m[lo] = (hi: D.count, val: cur)
        IntervalMap(m)

    /// The number of maximal runs, i.e. one more than the number of adjacent positions whose
    /// values differ (zero for an empty `D`).
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `IntervalMap.from([1, 2, 2, 1]).runs == 3`
    @get pub fn runs(self) -> Int:
        segs.len

    /// The value at position `i`.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// traps: when `i` is outside `D`
    /// example: `IntervalMap.from([1, 1, 2]).get(2) == 2`
    pub fn get(self, i: D) -> lends T:
        entry_val(segs.last_le(i.ord)!).val

    /// The maximal run containing position `i` and its value.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// order: the run's positions in ascending order
    /// traps: when `i` is outside `D`
    /// example: `IntervalMap.from([1, 1, 2]).run_at(1).range == 0..2`
    /// example: `IntervalMap.from([1, 1, 2]).run_at(1).val == 1`
    pub fn run_at(self, i: D) -> lends(self) (range: Range<D>, val: T):
        let run = segs.last_le(i.ord)!
        let lo = run.key
        let seg = entry_val(run)
        (range: D.nth(lo).l..D.nth(seg.hi - 1).r, val: seg.val)

    /// Give every position of `r` the value `val`, then merge it with equal neighbouring runs so
    /// all runs stay maximal.
    ///
    /// `on_old` is called with each overwritten piece (an old run overlapping `r`, clipped to `r`)
    /// and its old value; the map is fully repainted when `assign` returns.
    ///
    /// cost: \(O((1 + \mathit{overwritten}) \log \mathit{runs})\) amortized
    /// empty: `var m = IntervalMap.from([1, 2]); var old: List<Int> = []; m.assign(1..1, 9, on_old: (_, v) => old.push(v)); old == [] and m.runs == 2`
    /// order: `on_old` sees pieces in ascending positions
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `var m = IntervalMap<0..5, Int>(0); m.assign(1..3, 7); m.runs == 3`
    /// example: `var m = IntervalMap<0..5, Int>(0); m.assign(1..3, 7); m.assign(1..3, 0); m.runs == 1`
    /// example: `var m = IntervalMap.from([1, 1, 2, 2]); var old: List<Int> = []; m.assign(1..3, 9, on_old: (_, v) => old.push(v)); old == [1, 2]`
    pub fn assign(
        mut self,
        r: Range<D>,
        var val: T,
        on_old: (Range<D>, T) -> () = (_, _) => (),
    ) where T: Eq:
        let (lo, hi) = r.ends
        if lo >= hi: return
        var new_lo = lo
        var new_hi = hi
        var check_left = true
        var check_right = true
        if let run = segs.last_le(lo):
            let sl = run.key
            let seg = entry_val(run).clone()
            if seg.hi >= hi:
                on_old(r, seg.val)
                if seg.val == val: return
                if sl < lo:
                    segs[sl] = (hi: lo, val: seg.val.clone())
                    check_left = false
                else:
                    let _ = segs.remove(lo)
                if seg.hi > hi:
                    segs[hi] = (hi: seg.hi, val: seg.val.clone())
                    check_right = false
                if not check_left and not check_right:
                    segs[lo] = (hi:, val:)
                    return
            else:
                on_old(D.nth(lo).l..D.nth(seg.hi - 1).r, seg.val)
                if sl < lo:
                    if seg.val == val:
                        new_lo = sl
                    else:
                        segs[sl] = (hi: lo, val: seg.val.clone())
                    check_left = false
                else:
                    let _ = segs.remove(lo)
                var pos = seg.hi
                while pos < hi:
                    let old = segs.remove(pos)!
                    if old.hi <= hi:
                        on_old(D.nth(pos).l..D.nth(old.hi - 1).r, old.val)
                        pos = old.hi
                    else:
                        on_old(D.nth(pos).l..D.nth(hi - 1).r, old.val)
                        if old.val == val:
                            new_hi = old.hi
                        else:
                            segs[hi] = (hi: old.hi, val: old.val)
                        check_right = false
                        break
        if check_left:
            if let run = segs.last_lt(new_lo):
                let pl = run.key
                let pseg = entry_val(run)
                if pseg.val == val:
                    new_lo = pl
        if check_right:
            if let nseg = segs.get(new_hi).clone():
                if nseg.val == val:
                    let _ = segs.remove(new_hi)
                    new_hi = nseg.hi
        segs[new_lo] = (hi: new_hi, val:)

    /// Give position `i` the value `val` and return the value it had.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// traps: when `i` is outside `D`
    /// example: `var m = IntervalMap.from([1, 2]); m.assign_point(0, 5) == 1 and m.get(0) == 5`
    pub fn assign_point(mut self, i: D, var val: T) -> T where T: Eq:
        var old: ?T = None
        fn record(_: Range<D>, v: T): old = v
        self.assign(i.l..i.r, val, on_old: record)
        old!

    /// Give position `i` the value `val`; `assign_point` without the old value, and the
    /// write-through place for `m[i] = val`.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// traps: when `i` is outside `D`
    /// example: `var m = IntervalMap.from([1, 1]); m.set(1, 3); m.runs == 2`
    pub fn set(mut self, i: D, var val: T) where T: Eq:
        self.assign(i.l..i.r, val)

    /// Every run overlapping `r`, clipped to `r`, with its value. Clipping can make the first and
    /// last pieces shorter than their runs; they are not merged with anything.
    ///
    /// cost: \(O(\log \mathit{runs} + k)\) for `k` pieces
    /// empty: `IntervalMap.from([1, 2]).range(1..1).map(p => p.val).collect() == []`
    /// order: ascending positions
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `IntervalMap.from([1, 1, 2]).range(1..3).map(p => p.range).collect() == [1..2, 2..3]`
    pub fn range(self, r: Range<D>) -> yields (range: Range<D>, val: T):
        let (lo, hi) = r.ends
        var pos = lo
        while pos < hi:
            let run = segs.last_le(pos)!
            let seg = entry_val(run)
            let b = min(seg.hi, hi)
            yield (range: D.nth(pos).l..D.nth(b - 1).r, val: seg.val)
            pos = b

    /// Every maximal run with its value, last first.
    ///
    /// cost: \(O(1)\) per run
    /// empty: `IntervalMap<0..0, Int>(0).each_rev().map(p => p.val).collect() == []`
    /// order: descending positions
    /// traps: never
    /// example: `IntervalMap.from([1, 1, 2]).each_rev().map(p => p.val).collect() == [2, 1]`
    pub fn each_rev(self) -> yields lends(self) (range: Range<D>, val: T):
        var pos = D.count
        while pos > 0:
            let run = segs.last_lt(pos)!
            let sl = run.key
            let seg = entry_val(run)
            yield (range: D.nth(sl).l..D.nth(seg.hi - 1).r, val: seg.val)
            pos = sl

    /// The first position right of the cut `from` whose value satisfies `ok`, or `None`. Calls
    /// `ok` once per run, not per position.
    ///
    /// cost: \(O(\log \mathit{runs} + \mathit{skipped})\) for `skipped` runs that fail `ok`
    /// ties: `IntervalMap.from([1, 2, 1, 2]).first_where((0..0).r, v => v == 2) == Some(1)`
    /// traps: never
    /// example: `IntervalMap.from([1, 1, 2]).first_where((0..0).r, v => v == 2) == Some(2)`
    /// example: `IntervalMap.from([1, 1, 2]).first_where((0..1).r, v => v == 1) == Some(1)`
    /// example: `IntervalMap.from([1, 1, 2]).first_where((0..3).r, v => true) == None`
    pub fn first_where(self, from: Cut<D>, ok: T -> Bool) -> ?D:
        var pos = from.ord
        while pos < D.count:
            let run = segs.last_le(pos)!
            let seg = entry_val(run)
            if ok(seg.val): return Some(D.nth(pos))
            pos = seg.hi
        None

impl<D: Ordered> Seq<Range<D>> for IntervalSet<D>:
    /// Every maximal run.
    ///
    /// cost: \(O(1)\) per run
    /// empty: `IntervalSet<0..10>().each().collect() == []`
    /// order: ascending positions
    /// traps: never
    /// example: `var s = IntervalSet<0..10>(); s.add(6..7); s.add(1..3); s.each().collect() == [1..3, 6..7]`
    fn iter(self) -> yields lends Range<D>:
        for (l, h) in segs.items: yield D.nth(l).l..D.nth(h - 1).r

/// Dynamic union of disjoint maximal half-open intervals over domain `D` (KACTL
/// `IntervalContainer`). Maintains total `covered` length in \(O(1)\). \(O(\mathit{runs})\) space.
///
/// example: `var s = IntervalSet<0..10>(); s.add(1..3); s.add(3..5); s.runs == 1 and s.covered == 4`
pub struct IntervalSet<D: Ordered>:
    segs: Map<Int, Int>
    var total: Int

    /// An empty set of positions of `D`.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `IntervalSet<0..10>().covered == 0`
    pub fn new() -> IntervalSet<D>:
        IntervalSet(Map<Int, Int>(), 0)

    /// Add every position of `r`, merging runs that overlap or touch it into one maximal run.
    ///
    /// cost: \(O((1 + \mathit{merged}) \log \mathit{runs})\) amortized
    /// empty: `var s = IntervalSet<0..10>(); s.add(2..4); s.add(5..5); s.runs == 1 and s.covered == 2`
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `var s = IntervalSet<0..10>(); s.add(1..3); s.add(3..5); s.runs == 1 and s.covered == 4`
    pub fn add(mut self, r: Range<D>):
        var (lo, hi) = r.ends
        if lo >= hi: return
        if let run = segs.last_le(lo):
            let pl = run.key
            let ph = run.val
            if ph >= lo:
                lo = pl
                hi max= ph
                total -= ph - pl
                let _ = segs.remove(pl)
        while let run = segs.last_le(hi):
            let nl = run.key
            let nh = run.val
            if nl < lo: break
            hi max= nh
            total -= nh - nl
            let _ = segs.remove(nl)
        segs[lo] = hi
        total += hi - lo

    /// Remove every position of `r`; a run straddling an end of `r` is cut there.
    ///
    /// cost: \(O((1 + \mathit{split}) \log \mathit{runs})\) amortized
    /// empty: `var s = IntervalSet<0..10>(); s.add(2..4); s.remove(3..3); s.runs == 1 and s.covered == 2`
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `var s = IntervalSet<0..10>(); s.add(0..5); s.remove(1..2); s.runs == 2 and s.covered == 4`
    pub fn remove(mut self, r: Range<D>):
        let (lo, hi) = r.ends
        if lo >= hi: return
        if let run = segs.last_lt(lo):
            let pl = run.key
            let ph = run.val
            if ph > lo:
                segs[pl] = lo
                total -= ph - lo
                if ph > hi:
                    segs[hi] = ph
                    total += ph - hi
        while let run = segs.last_lt(hi):
            let nl = run.key
            let nh = run.val
            if nl < lo: break
            let _ = segs.remove(nl)
            total -= nh - nl
            if nh > hi:
                segs[hi] = nh
                total += nh - hi

    /// Whether every position of `r` is in the set, i.e. one run covers `r`.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// empty: `IntervalSet<0..10>().contains_range(3..3) == true`
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `var s = IntervalSet<0..10>(); s.add(2..4); s.add(4..6); s.contains_range(3..6) == true`
    /// example: `var s = IntervalSet<0..10>(); s.add(2..4); s.contains_range(3..5) == false`
    pub fn contains_range(self, r: Range<D>) -> Bool:
        let (lo, hi) = r.ends
        if lo >= hi: return true
        if let run = segs.last_le(lo): return hi <= run.val
        false

    /// The maximal run containing position `i`, or `None` when `i` is not in the set.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// order: the run's positions in ascending order
    /// traps: when `i` is outside `D`
    /// example: `var s = IntervalSet<0..10>(); s.add(2..4); s.run_at(3) == Some(2..4)`
    /// example: `var s = IntervalSet<0..10>(); s.add(2..4); s.run_at(4) == None`
    pub fn run_at(self, i: D) -> ?Range<D>:
        let x = i.ord
        if let run = segs.last_le(x):
            let l = run.key
            let h = run.val
            if x < h: return Some(D.nth(l).l..D.nth(h - 1).r)
        None

    /// The first position at or after `from` that is in the set, or `None`.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// traps: when `from` is outside `D`
    /// example: `var s = IntervalSet<0..10>(); s.add(5..7); s.next_covered(2) == Some(5)`
    /// example: `var s = IntervalSet<0..10>(); s.add(5..7); s.next_covered(7) == None`
    pub fn next_covered(self, var from: D) -> ?D:
        let x = from.ord
        if self.contains(from): return Some(from)
        if let run = segs.first_gt(x): return Some(D.nth(run.key))
        None

    /// The first position at or after `from` that is not in the set (a dynamic mex), or `None`
    /// when every position from `from` to the end of `D` is covered.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// traps: when `from` is outside `D`
    /// example: `var s = IntervalSet<0..10>(); s.add(0..3); s.next_gap(1) == Some(3)`
    /// example: `var s = IntervalSet<0..10>(); s.add(5..10); s.next_gap(6) == None`
    pub fn next_gap(self, from: D) -> ?D:
        let x = from.ord
        var g = x
        if let run = segs.last_le(x):
            let h = run.val
            if x < h: g = h
        if g < D.count: Some(D.nth(g)) else: None

    /// The number of positions in the set.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var s = IntervalSet<0..10>(); s.add(1..3); s.add(6..7); s.covered == 3`
    @get pub fn covered(self) -> Int:
        total

    /// The number of maximal runs.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var s = IntervalSet<0..10>(); s.add(1..3); s.add(6..7); s.runs == 2`
    @get pub fn runs(self) -> Int:
        segs.len

impl<D: Ordered> Contains<D> for IntervalSet<D>:
    /// Whether position `i` is in the set.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// traps: when `i` is outside `D`
    /// example: `var s = IntervalSet<0..10>(); s.add(2..4); s.contains(3) and not s.contains(4)`
    fn contains(self, i: D) -> Bool:
        let x = i.ord
        if let run = segs.last_le(x): return x < run.val
        false

impl Seq<Range<Int>> for SparseIntervalSet:
    /// Every maximal interval.
    ///
    /// cost: \(O(1)\) per interval
    /// empty: `SparseIntervalSet().each().collect() == []`
    /// order: ascending coordinates
    /// traps: never
    /// example: `var s = SparseIntervalSet(); s.add(10..12); s.add(0..3); s.each().collect() == [0..3, 10..12]`
    fn iter(self) -> yields lends Range<Int>:
        for (l, h) in segs.items: yield l..h

/// Dynamic union of disjoint half-open integer intervals `[lo, hi)` over unbounded `Int`
/// coordinates. \(O(\mathit{runs})\) space.
///
/// example: `var s = SparseIntervalSet(); s.add(2..5); s.add(4..7); s.covered == 5`
pub struct SparseIntervalSet:
    segs: Map<Int, Int>
    var total: Int

    /// An empty set of `Int` coordinates, unbounded in both directions.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `SparseIntervalSet().covered == 0`
    pub fn new() -> SparseIntervalSet:
        SparseIntervalSet(Map<Int, Int>(), 0)

    /// Add every coordinate of the half-open `r`, merging runs that overlap or touch it.
    ///
    /// cost: \(O((1 + \mathit{merged}) \log \mathit{runs})\) amortized
    /// empty: `var s = SparseIntervalSet(); s.add(2..4); s.add(5..5); s.runs == 1 and s.covered == 2`
    /// traps: never
    /// example: `var s = SparseIntervalSet(); s.add(-5..0); s.add(0..5); s.runs == 1 and s.covered == 10`
    pub fn add(mut self, r: Range<Int>):
        var lo = Int(r.start)
        var hi = Int(r.end)
        if lo >= hi: return
        if let run = segs.last_le(lo):
            let pl = run.key
            let ph = run.val
            if ph >= lo:
                lo = pl
                hi max= ph
                total -= ph - pl
                let _ = segs.remove(pl)
        while let run = segs.last_le(hi):
            let nl = run.key
            let nh = run.val
            if nl < lo: break
            hi max= nh
            total -= nh - nl
            let _ = segs.remove(nl)
        segs[lo] = hi
        total += hi - lo

    /// Remove every coordinate of the half-open `r`; a run straddling an end of `r` is cut there.
    ///
    /// cost: \(O((1 + \mathit{split}) \log \mathit{runs})\) amortized
    /// empty: `var s = SparseIntervalSet(); s.add(2..4); s.remove(3..3); s.runs == 1 and s.covered == 2`
    /// traps: never
    /// example: `var s = SparseIntervalSet(); s.add(0..10); s.remove(3..4); s.runs == 2 and s.covered == 9`
    pub fn remove(mut self, r: Range<Int>):
        let lo = Int(r.start)
        let hi = Int(r.end)
        if lo >= hi: return
        if let run = segs.last_lt(lo):
            let pl = run.key
            let ph = run.val
            if ph > lo:
                segs[pl] = lo
                total -= ph - lo
                if ph > hi:
                    segs[hi] = ph
                    total += ph - hi
        while let run = segs.last_lt(hi):
            let nl = run.key
            let nh = run.val
            if nl < lo: break
            let _ = segs.remove(nl)
            total -= nh - nl
            if nh > hi:
                segs[hi] = nh
                total += nh - hi

    /// The least coordinate `>= x` that is not in the set; always exists, since the set is finite.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// traps: never
    /// example: `var s = SparseIntervalSet(); s.add(0..3); s.next_gap(1) == 3`
    /// example: `SparseIntervalSet().next_gap(-7) == -7`
    pub fn next_gap(self, x: Int) -> Int:
        if let run = segs.last_le(x):
            let h = run.val
            if x < h: return h
        x

    /// The total number of coordinates in the set.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var s = SparseIntervalSet(); s.add(0..3); s.add(10..12); s.covered == 5`
    @get pub fn covered(self) -> Int:
        total

    /// The number of maximal intervals.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var s = SparseIntervalSet(); s.add(0..3); s.add(10..12); s.runs == 2`
    @get pub fn runs(self) -> Int:
        segs.len

impl Contains<Int> for SparseIntervalSet:
    /// Whether the coordinate `x` is in the set.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// traps: never
    /// example: `var s = SparseIntervalSet(); s.add(10..20); s.contains(19) and not s.contains(20)`
    fn contains(self, x: Int) -> Bool:
        if let run = segs.last_le(x): return x < run.val
        false

@test
fn interval_map_basic_and_coalescing():
    domain P = 1..=10
    var m = IntervalMap<P, Int>.new(0)
    assert m.runs == 1
    assert m.get(P(1)) == 0 and m.get(P(10)) == 0
    var over1 = List<(range: Range<P>, val: Int)>()
    m.assign(P(3)..=P(7), 5, on_old: (r, v) => over1.push((range: r, val: v)))
    assert over1.len == 1
    assert over1[0].range.len == 5 and over1[0].val == 0
    assert m.runs == 3
    var over2 = List<(range: Range<P>, val: Int)>()
    m.assign(P(1)..=P(2), 5, on_old: (r, v) => over2.push((range: r, val: v)))
    assert over2.len == 1 and over2[0].val == 0
    assert m.runs == 2
    assert m.run_at(P(4)).range.len == 7
    assert m.assign_point(P(4), 9) == 5
    assert m.runs == 4
    assert m.assign_point(P(4), 5) == 9
    assert m.runs == 2

@test
fn interval_map_from_and_empty_domain():
    domain E = 0..0
    var em = IntervalMap<E, Int>.new(7)
    assert em.runs == 0
    let seen = sum(1 for _ in em.each())
    assert seen == 0
    domain P = 0..6
    let a: [P]Int = [P] i => [1, 1, 2, 2, 2, 1][i.ord]
    let m = IntervalMap<P, Int>.from(a)
    assert m.runs == 3
    for i in P: assert m.get(i) == a[i]

@test
fn interval_map_matches_dense_array():
    domain P = 1..=25
    var rng = Rng(42)
    var m = IntervalMap<P, Int>.new(0)
    var ref_a: [P]Int = 0
    for _ in 0..200:
        let l = rng.int(1, 25)
        let r = rng.int(l, 25)
        let v = rng.int(0, 4)
        var pos = l
        var over = List<(range: Range<P>, val: Int)>()
        m.assign(P(l)..=P(r), v, on_old: (rg, old_v) => over.push((range: rg, val: old_v)))
        for (rg, old_v) in over:
            for i in rg:
                assert i.ord + 1 == pos
                assert ref_a[i] == old_v
                ref_a[i] = v
                pos += 1
        assert pos == r + 1
        // Verify maximal-run invariant and pointwise agreement.
        var prev_val: ?Int = None
        var covered = 0
        for (rg, cur_v) in m.each():
            if let pv = prev_val: assert pv != cur_v
            prev_val = cur_v
            covered += rg.len
            for i in rg: assert ref_a[i] == cur_v
        assert covered == 25

impl<T: Clone> Seq<(range: Range<Int>, val: T)> for SparseIntervalMap<T>:
    /// Every maximal run with its value.
    ///
    /// cost: \(O(1)\) per run
    /// empty: `SparseIntervalMap(3, 3, 0).each().map(p => p.val).collect() == []`
    /// order: ascending coordinates
    /// traps: never
    /// example: `var m = SparseIntervalMap(0, 10, 0); m.assign(3..5, 1); m.each().map(p => p.val).collect() == [0, 1, 0]`
    fn iter(self) -> yields lends(self) (range: Range<Int>, val: T):
        for (s, seg) in segs.items: yield (range: s..seg.hi, val: seg.val)

/// Interval partition map over unbounded `Int` coordinates `[lo, hi)` (ODT without coordinate compression).
/// Maintains maximal constant runs; `assign` is \(O((1 + \mathit{removed}) \log \mathit{runs})\) amortized.
///
/// example: `SparseIntervalMap(-100, 100, 2).runs == 1`
pub struct SparseIntervalMap<T: Clone>:
    _init: T
    lo: Int
    pub hi: Int
    segs: Map<Int, (hi: Int, val: T)>

    fn split(mut self, x: Int):
        if let run = segs.last_le(x):
            let s = run.key
            let seg = entry_val(run).clone()
            if s < x < seg.hi:
                segs[s] = (hi: x, val: seg.val.clone())
                segs[x] = (hi: seg.hi, val: seg.val.clone())

    fn merge_at(mut self, x: Int) where T: Eq:
        if let cur = segs.get(x).clone():
            if let run = segs.last_lt(x):
                let pl = run.key
                let p = entry_val(run).clone()
                if p.hi == x and p.val == cur.val:
                    let _ = segs.remove(x)
                    segs[pl] = (hi: cur.hi, val: p.val)

    /// A map giving every coordinate of `lo..hi` the value `init`: one run, or None when `lo == hi`.
    ///
    /// cost: \(O(1)\)
    /// traps: when `lo > hi`
    /// example: `SparseIntervalMap(0, 1_000_000_000, 0).runs == 1`
    pub fn new(lo: Int, hi: Int, var init: T) -> SparseIntervalMap<T>:
        assert lo <= hi, "`SparseIntervalMap` needs `lo <= hi`"
        var m = Map<Int, (hi: Int, val: T)>()
        if lo < hi: m[lo] = (hi:, val: init.clone())
        SparseIntervalMap(init, lo, hi, m)

    /// The number of maximal runs of equal values.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var m = SparseIntervalMap(0, 10, 0); m.assign(3..5, 1); m.runs == 3`
    @get pub fn runs(self) -> Int:
        segs.len

    /// The value at coordinate `i`.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// traps: when `i` is outside `lo..hi`
    /// example: `var m = SparseIntervalMap(0, 10, 0); m.assign(3..5, 1); m.get(4) == 1`
    pub fn get(self, i: Int) -> lends T:
        assert lo <= i < hi, "`get` coordinate outside the map"
        entry_val(segs.last_le(i)!).val

    /// The maximal run containing coordinate `i` and its value.
    ///
    /// cost: \(O(\log \mathit{runs})\)
    /// order: the run's coordinates in ascending order
    /// traps: when `i` is outside `lo..hi`
    /// example: `var m = SparseIntervalMap(0, 10, 0); m.assign(3..5, 1); m.run_at(7).range == 5..10`
    pub fn run_at(self, i: Int) -> lends(self) (range: Range<Int>, val: T):
        assert lo <= i < hi, "`run_at` coordinate outside the map"
        let run = segs.last_le(i)!
        let s = run.key
        let seg = entry_val(run)
        (range: s..seg.hi, val: seg.val)

    /// Give every coordinate of `r` the value `val`, then merge with equal neighbouring runs.
    /// `on_old` is called with each old run overlapping `r`, clipped to `r`, and its old value; the
    /// map is fully repainted when `assign` returns.
    ///
    /// cost: \(O((1 + \mathit{removed}) \log \mathit{runs})\) amortized
    /// empty: `var m = SparseIntervalMap(0, 10, 0); var old: List<Int> = []; m.assign(4..4, 2, on_old: (_, v) => old.push(v)); old == [] and m.runs == 1`
    /// order: `on_old` sees pieces in ascending coordinates
    /// traps: when a non-empty `r` reaches outside `lo..hi`
    /// example: `var m = SparseIntervalMap(0, 10, 0); m.assign(3..5, 1); m.assign(5..7, 1); m.runs == 3`
    /// example: `var m = SparseIntervalMap(0, 10, 0); m.assign(3..5, 1); var old: List<Int> = []; m.assign(4..6, 2, on_old: (_, v) => old.push(v)); old == [1, 0]`
    pub fn assign(
        mut self,
        r: Range<Int>,
        var val: T,
        on_old: (Range<Int>, T) -> () = (_, _) => (),
    ) where T: Eq:
        let (a, b) = (Int(r.start), Int(r.start) + r.len)
        if a >= b: return
        assert lo <= a and b <= hi, "`assign` range outside the map"
        self.split(a)
        self.split(b)
        var pos = a
        while pos < b:
            let old = segs.remove(pos)!
            on_old(pos..old.hi, old.val)
            pos = old.hi
        segs[a] = (hi: b, val:)
        self.merge_at(b)
        self.merge_at(a)

    /// Replace the value `v` of every run overlapping `r`, clipped to `r`, with `f(v)`, then merge
    /// equal neighbours. `f` is called once per piece, in ascending order.
    ///
    /// An empty `r` never calls `f`.
    ///
    /// cost: \(O((1 + \mathit{touched}) \log \mathit{runs})\)
    /// empty: `var m = SparseIntervalMap(0, 10, 0); m.update(4..4, v => v + 1); m.runs == 1 and m.get(4) == 0`
    /// traps: when a non-empty `r` reaches outside `lo..hi`
    /// example: `var m = SparseIntervalMap(0, 10, 0); m.assign(3..5, 1); m.update(0..4, v => v + 1); m.get(0) == 1 and m.get(3) == 2 and m.get(4) == 1`
    pub fn update(mut self, r: Range<Int>, f: T -> T) where T: Eq:
        let (a, b) = (Int(r.start), Int(r.start) + r.len)
        if a >= b: return
        assert lo <= a and b <= hi, "`update` range outside the map"
        self.split(a)
        self.split(b)
        var starts: List<Int> = []
        var pos = a
        while pos < b:
            let seg = segs.get(pos)!.clone()
            segs[pos] = (hi: seg.hi, val: f(seg.val))
            starts.push(pos)
            pos = seg.hi
        self.merge_at(b)
        for k in (0..starts.len).rev: self.merge_at(starts[k])

    /// Every run overlapping `r`, clipped to `r`, with its value.
    ///
    /// cost: \(O(\log \mathit{runs} + k)\) for `k` pieces
    /// empty: `SparseIntervalMap(0, 10, 0).range(4..4).map(p => p.val).collect() == []`
    /// order: ascending coordinates
    /// traps: when a non-empty `r` reaches outside `lo..hi`
    /// example: `var m = SparseIntervalMap(0, 10, 0); m.assign(3..5, 1); m.range(4..6).map(p => p.range).collect() == [4..5, 5..6]`
    /// example: `var m = SparseIntervalMap(-5, 5, 0); m.assign(-2..1, 1); m.range(..).map(p => p.range).collect() == [-5..-2, -2..1, 1..5]`
    ///
    /// An end of `r` left out is the map's own end, so `m.range(..=2)` is every run from `lo`
    /// through 2 (decision 812).
    pub fn range(self, r: Bounds<Int>) -> yields (range: Range<Int>, val: T):
        let a = r.lo ?? lo
        var b = hi
        if let x = r.hi:
            if not r.hi_in: b = x
            elif x < a: return
            else:
                assert x < hi, "`range` outside the map"
                b = x + 1
        if a >= b: return
        assert lo <= a and b <= hi, "`range` outside the map"
        var pos = a
        while pos < b:
            let run = segs.last_le(pos)!
            let seg = entry_val(run)
            let e = min(seg.hi, b)
            yield (range: pos..e, val: seg.val)
            pos = e

    /// Every maximal run with its value, last first.
    ///
    /// cost: \(O(1)\) per run
    /// empty: `SparseIntervalMap(3, 3, 0).each_rev().map(p => p.val).collect() == []`
    /// order: descending coordinates
    /// traps: never
    /// example: `var m = SparseIntervalMap(0, 10, 0); m.assign(3..5, 1); m.each_rev().map(p => p.range).collect() == [5..10, 3..5, 0..3]`
    pub fn each_rev(self) -> yields lends(self) (range: Range<Int>, val: T):
        let all = [(s, seg) for (s, seg) in segs.items]
        for k in (0..all.len).rev: yield (range: all[k].0..all[k].1.hi, val: all[k].1.val)

impl Show for SparseIntervalMap<T: Clone + Show>:
    fn show(z):
        var out = ""
        for run in z.each():
            if not out.is_empty: out += ", "
            out += "{run.range.l}..{run.range.r}={run.val}"
        out

impl Show for IntervalMap<D: Ordered, T: Clone + Show>:
    /// Each run as `range: value`, comma-separated, in key order; `empty` for an empty `D`.
    ///
    /// example: `var m = IntervalMap<0..5, Int>(0); m.assign(1..3, 7); "{m}" == "0..1: 0, 1..3: 7, 3..5: 0"`
    fn show(m):
        var out = ""
        for run in m.each():
            if not out.is_empty: out += ", "
            out += "{run.range.start}..{run.range.end}: {run.val}"
        if out.is_empty: "empty" else: out

impl Show for IntervalSet<D: Ordered>:
    /// Its runs in key order, comma-separated; `empty` when nothing is covered.
    ///
    /// example: `var s = IntervalSet<0..10>(); s.add(1..3); s.add(5..7); "{s}" == "1..3, 5..7"`
    fn show(s):
        var out = ""
        for r in s.each():
            if not out.is_empty: out += ", "
            out += "{r.start}..{r.end}"
        if out.is_empty: "empty" else: out

impl Show for SparseIntervalSet:
    /// Its runs in order, comma-separated; `empty` when nothing is covered.
    ///
    /// example: `var s = SparseIntervalSet(); s.add(-5..0); s.add(2..4); "{s}" == "-5..0, 2..4"`
    fn show(s):
        var out = ""
        for r in s.each():
            if not out.is_empty: out += ", "
            out += "{r.start}..{r.end}"
        if out.is_empty: "empty" else: out
