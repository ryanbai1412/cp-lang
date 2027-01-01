// expect: ok, output "1 3\n4"
// rule: 05.5.3 05.7.6
// Both indexed cells relay the borrowed layout. The loan ends at the final read.
fn keep():
    var a = [1, 2, 3]
    var xs = [[List<Slice<List<Int>>>.new()]]
    for w in a.windows(2):
        xs[0][0].push(w)
    print(xs[0][0][0].first!, xs[0][0][1].last!)
    a.push(4)
    print(a.len)
keep()
