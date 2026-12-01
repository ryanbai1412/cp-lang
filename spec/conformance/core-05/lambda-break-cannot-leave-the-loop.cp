// expect: E0501
// rule: 05.10.7
// A lambda's body is outside the loops around it: `break` has no loop to leave; return instead.
for i in 0..3:
    let f = (x: Int) =>
        if x > 1: break // <- here
        x
    print(f(i))
