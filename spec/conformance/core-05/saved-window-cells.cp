// expect: ok, output "0 1 3\n4"
// rule: 05.5.3 07.6.2
fn keep():
    var a = [1, 2, 3]
    var xs = [[List<Slice<List<Int>>>.new(), List.new()]]
    for w in a.windows(2):
        xs[0][1].push(w)
    print(xs[0][0].len, xs[0][1][0].first!, xs[0][1][1].last!)
    a.push(4)
    print(a.len)
keep()
