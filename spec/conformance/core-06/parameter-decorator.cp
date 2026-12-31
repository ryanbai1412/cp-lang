// expect: E0103
// rule: 06.1.5
// has: "a parameter without a decorator"
// A misplaced decorator gives one syntax error and leaves the parameter intact.
fn size<T>(
    xs: List<T>,
    @reject(when: T = Bool, "pass a test", code: E0303) p: T -> Bool = _ => true, // <- here
) -> Int = xs.count(p)
print(size([true]))
