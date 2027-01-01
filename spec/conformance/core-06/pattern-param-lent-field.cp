// expect: E0603
// rule: 06.1.3
// has: "(_, x)"
fn second((_, x): (Int, List<Int>)) -> List<Int> = x // <- here
print(second((1, [2])))
