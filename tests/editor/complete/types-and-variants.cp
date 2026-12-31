struct Point(x: Int, y: Int)
enum Shape:
    Circle(r: Int)
    Square(side: Int)
enum Dir = North | South
domain Vtx = 1..=6
fn f() -> Int:
    let p = Po‸1
    let s = Ci‸2
    let t = Sh‸3
    let d = N‸4
    let v = Vt‸5
    1
// expect 1: Pos, Point, PotentialDsu, PointSet, Poly, polygon_area ...
// expect 2: Circle, circle_circle_tangents, circle_intersect, circle_line_intersect, circle_tangents, circles_union_area ...
// expect 3: Shape, shuffle, shift, shift_and, shift_saturating, show_fields ...
// expect 4: North, Neg, Neither, next_permutation, ntt, adjacency ...
// expect 5: Vtx, divisors_from_factors, min_vertex_cover, prev_permutation, primitive_root, sieve_multiplicative ...
// expect-diags: E0201@153..155, E0201@168..170, E0201@183..185, E0201@198..199, E0201@212..214
