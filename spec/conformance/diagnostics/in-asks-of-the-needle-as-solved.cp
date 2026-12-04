// expect: E0606
// has: "`in` is for sets, maps and ranges, where it is fast"
// `in` asks its bound of each type as solved so far: the needle `(a, b)` holds the loop
// variables' types, and a set of records has no `Contains` for a tuple (R12.4.7).
let wanted = Set([(w: 1, h: 2)])
for a in 1..=3:
    for b in 1..=3:
        if (a, b) in wanted:  // <- here
            print(a)
