// S21: a domain written `[m]` shows as its range, at the top level and in a fn body, never as
// a sentinel id (check.md 4.1).
let m = 5
var a: [m]Int = 0
fn f(k: Int):
    var b: [k]Int = 0
    print(b[0])
//        ^ std.list.Array<0..k, Int>
f(m)
print(a[0])
//    ^ std.list.Array<0..m, Int>
