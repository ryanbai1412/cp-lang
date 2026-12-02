// expect: E0602
// rule: 05.11.1
// The call reads the passed place through its parameter and its fn writes that place (R10):
// two accesses, one a write, so it is E0602 (decision 783); a `.clone()` argument passes.
struct S:
    xs: List<Int>
    fn sum_then_clear(self) -> Int:
        var t = 0
        for x in xs:
            t += x
            g = S([])
        t
var g = S([1, 2, 3])
print(g.sum_then_clear(), g.xs.len) // <- here
