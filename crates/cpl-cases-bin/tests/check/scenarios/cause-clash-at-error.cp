// A comparison that reaches an earlier error is that error's and says nothing more; a real mismatch is still said (check.md 4.3).
fn f(mut xs: List<Str>):
    print(xs.len)

var p = [(nope, 1)]
//        ^^^^ E0201
f(mut p)
var q = [(1, 2)]
f(mut q)
//    ^ E0302
