// expect: ok, output "3\n3"
// rule: 05.9.2
// The same inside a fn: what `c` borrows from `cuts` ends when the turn does.
fn go():
    for k in 0..2:
        var cuts = [List<Int>() for _ in 0..3]
        for l in [1, 2]: cuts[l].push(l)
        var got = [c.sorted() for c in cuts]
        print(got.len)
go()
