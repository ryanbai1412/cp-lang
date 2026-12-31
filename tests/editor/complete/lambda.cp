fn f(xs: List<Int>) -> Int:
    let ys = xs.map(item => it‸1 + 1)
    let zs = xs.map((v: Int) => v‸2 * 2)
    let w = ite‸3
    ys.len + zs.len + w
// expect-not 3: item
// expect 1: item, iterate, items, binomial_transform, bit, bit_ceil ...
// expect 2: v, ceil_div, check_value, convex_hull, convex_hull_idx, convolve ...
// expect 3: iterate, items, Items, bit_ceil, bit_len, circle_circle_tangents ...
// expect-diags: E0201@56..58, E0201@115..118
