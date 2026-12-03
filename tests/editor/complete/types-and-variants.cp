struct Point(x: Int, y: Int)
enum Shape:
    Circle(r: Int)
    Square(side: Int)
enum Dir = North | South
fn f() -> Int:
    let p = Po‸1
    let s = Ci‸2
    let t = Sh‸3
    let d = N‸4
    1
// expect 1: Point, PotentialDsu, Pos, polygon_area, polygon_cut, popcount ...
// expect 2: Circle, circle_circle_tangents, circle_intersect, circle_line_intersect, circle_tangents, circles_union_area ...
// expect 3: Shape, shuffle, South, ends_with, floyd_warshall, flush ...
// expect 4: North, Neg, Neither, next_permutation, ntt, Point ...
// expect-diags: E0201@134..136, E0201@149..151, E0201@164..166, E0201@179..180
