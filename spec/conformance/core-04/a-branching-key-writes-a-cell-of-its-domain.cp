// expect: ok, output "5 7\n12 0"
// input: "3\n9\n"
// rule: 04.3.1
// A key that is an `if` whose branches are positions of the array's domain writes a cell, as it
// reads one: `kept[if c: a else: b] = v`, and `op=` too.
domain Pos = 1..=2
for _ in 0..2:
    let n: 1..=10 = read()
    var kept: [Pos]Int = 0
    let (a, b) = (Pos(1), Pos(2))
    kept[if n > 2: a else: b] = 5
    kept[if n > 5: a else: b] += 7
    print(kept[a], kept[b])
