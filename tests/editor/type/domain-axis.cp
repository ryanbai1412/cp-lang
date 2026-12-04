let m = 5
var ‸1a: [‸2m]Int = 0
fn f(k: Int):
    var ‸3b: [k]Int = 0
    print(‸4b[0])
f(m)
print(‸5a[0])
// A domain written `[m]` shows as its range, never as a sentinel id (check.md S21).
// expect 1: std.list.Array<0..m, Int>
// expect 2: Int
// expect 3: std.list.Array<0..k, Int>
// expect 4: std.list.Array<0..k, Int>
// expect 5: std.list.Array<0..m, Int>
// expect-diags: none
