// expect: E0602
// rule: 05.5.3
fn keep():
    var a = [1, 2, 3]
    var xs = [[List<Slice<List<Int>>>.new()]]
    for w in a.windows(2):
        xs[0][0].push(w)
    a.push(4) // <- here
    print(xs[0][0][0].first!)
keep()
