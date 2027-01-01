struct Point(x: Int, y: Po‸1)
type Grid = List<List<Int>>
type Pair = ‸12
type Edge = (u: Int, v: ‸13)
type Two = (Int, ‸14)
trait Shaped:
    fn area(self) -> Int
fn f<Tw: Sha‸2>(a: ‸3, g: Gr‸4) -> In‸5:
    let p: List<‸6> = List()
    let q: ?Tw‸7 = None
    let m: [‸9]Int = [3] 0
    let w: [Tw‸10]‸11
    1
impl Sh‸8 for Point:
    fn area(self) -> Int = self.x
// expect 1: Point, PotentialDsu, PointSet, Poly, Optional, Palindromes
// expect 10: Tw, two_color, two_edge_components, bit_width, starts_with, take_while
// expect 11: Tw, Edge, Grid, Point, Two, Bool ...
// expect 12: Edge, Grid, Point, Two, Bool, Char ...
// expect 13: Edge, Grid, Point, Two, Bool, Char ...
// expect 14: Edge, Grid, Point, Two, Bool, Char ...
// expect 2: Shaped
// expect 3: Tw, Edge, Grid, Point, Two, Bool ...
// expect 4: Grid, Graph, Group, GraphicMatroid, GridCols, GridRows ...
// expect 5: Int, Input, Interactor, IntervalMap, IncrementalBridges, IndexedHeap ...
// expect 6: Tw, Edge, Grid, Point, Two, Bool ...
// expect 7: Tw, Two, TwoSat
// expect 8: Shaped, Show, ShowPart, Hash
// expect 9: p, q, a, g, Tw, f ...
// expect-diags: E0204@24..26, E0105@68..68, E0105@93..94, E0204@162..165, E0204@167..168, E0105@170..171, E0204@175..177, E0204@182..184, E0105@202..203, E0103@204..205, E0501@246..251, E0105@275..275, E0204@287..289
