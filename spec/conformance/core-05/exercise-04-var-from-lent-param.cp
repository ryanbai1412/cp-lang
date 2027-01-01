// expect: E0403
// rule: 05.7.1
fn twice(xs: List<Int>) -> List<Int>:
    var ys = xs
    ys.extend(xs) // <- here
    ys
