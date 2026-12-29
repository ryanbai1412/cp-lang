// An arity error in a lambda argument of an overloaded callee is one diagnostic (check.md K5),
// and so is a lambda no form takes without its label.
fn main():
    var xs = [3, 1, 2]
    xs.sort(cmp: (a, b, c) => a < b)
//               ^^^^^^^^^^^^^^^^^^ E0303
    xs.sort(b => -b)
//  ^^^^^^^^^^^^^^^^ E0303
    xs.sort(by: b => -b)
    print(xs)
main()
