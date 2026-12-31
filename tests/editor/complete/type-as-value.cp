struct Point(x: Int, y: Int)
fn f(k: Int) -> Int:
    let a = Po‸1(1, 2)
    let b = In‸2(3)
    let c = k + Po‸3 + 1
    let d = max(k, Poi‸4)
    let e = Opti‸5.none()
    k
// A type's name is a value only called or as a path's head (complete.md §5): before a `(` it
// offers the types a call builds or converts to, before a `.` any type, and before any other
// token none.
// expect-not 3: Point, PotentialDsu
// expect-not 4: Point
// expect 1: Point, PotentialDsu, Pos, PointSet, Poly, polygon_area ...
// expect 2: Int, Input, Interactor, IntervalMap, Inside, IncrementalBridges ...
// expect 3: Pos, polygon_area, polygon_cut, popcount, pow, pow_mod ...
// expect 4: point_action, point_location_planar
// expect 5: Optional
// expect-diags: E0201@62..64, E0201@83..85, E0201@131..134, E0201@148..152
