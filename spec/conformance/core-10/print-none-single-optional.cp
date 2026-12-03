// expect: ok, output "- 5\n- 1 -"
// rule: 10.3.7
// `print(x, none: d)` prints a single `?T` that is `None` as `d`, beside a `?T` sequence's gaps.
let a: ?Int = None
let b: ?Int = 5
print(a, b, none: "-")
let xs: List<?Int> = [None, Some(1), None]
print(xs, none: "-")
