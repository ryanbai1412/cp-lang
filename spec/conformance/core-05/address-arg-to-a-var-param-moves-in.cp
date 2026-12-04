// expect: E0503
// rule: 05.2.3
// has: "a `var` parameter takes the value, which moves in"
// C's `&xs` given to a `var` parameter: the argument is unmarked and moves in.
fn grown(var xs: List<Int>) -> Int:
    xs.push(1)
    return xs.len
let xs = [1, 2]
print(grown(&xs)) // <- here
