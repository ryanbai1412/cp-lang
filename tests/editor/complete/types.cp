struct Point(x: Int, y: Po‸1)
type Grid = List<List<Int>>
trait Shaped:
    fn area(self) -> Int
fn f<Tw: Sha‸2>(a: ‸3, g: Gr‸4) -> In‸5:
    let p: List<‸6> = List()
    let q: ?Tw‸7 = None
    1
impl Sh‸8 for Point:
    fn area(self) -> Int = self.x
// expect 1: Point, PotentialDsu, Optional, Palindromes
// expect 2: Shaped
// expect 3: Tw, Grid, Point, Bool, Char, F64 ...
// expect 4: Grid, Graph, Group, BeatsSegTree, FlowGraph, RingRange ...
// expect 5: Int, Input, Interactor, IntervalMap, Point, MinHeap ...
// expect 6: Tw, Grid, Point, Bool, Char, F64 ...
// expect 7: Tw, TwoSat
// expect 8: Shaped, Show, Hash
// expect-diags: E0204@24..26, E0204@104..107, E0204@109..110, E0103@112..113, E0204@117..119, E0204@124..126, E0103@144..145, E0103@146..147, E0806@148..154, E0204@188..190
