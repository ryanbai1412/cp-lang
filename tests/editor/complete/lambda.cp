fn f(xs: List<Int>) -> Int:
    let ys = xs.map(item => it‸1 + 1)
    let zs = xs.map((v: Int) => v‸2 * 2)
    let w = ite‸3
    ys.len + zs.len + w
// expect-not 3: item
// expect 1: item, iterate, binomial_transform, bit, bit_ceil, bit_len ...
// expect 2: v, ceil_div, check_value, convex_hull, convex_hull_idx, convolve ...
// expect 3: iterate, bit_ceil, bit_len, circle_circle_tangents, circle_intersect, circle_line_intersect ...
// expect-diags: E0201@56..58, E0201@115..118
