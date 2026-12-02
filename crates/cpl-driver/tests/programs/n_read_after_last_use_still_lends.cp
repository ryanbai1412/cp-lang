// expect: E0608
// rule: R05.2.2
// `Some(out)` moves `out` (a constructor takes its argument), so reading it after is E0608.
fn g(n: Int) -> ?List<Int>:
    var out = [n]
    let r = Some(out)
    print(out.len) // <- here
    return r
print(match g(2):
    Some(xs) => xs.len
    None => 0)
