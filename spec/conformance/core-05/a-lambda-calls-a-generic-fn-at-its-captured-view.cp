// expect: ok, output "2 3 4\n1 2 3 4\n3 4"
// rule: 05.10.1
// `t.g()` as a value is a lambda capturing the view `t` of the caller's `s`: `g`'s instance in it is the one at that view, as at a direct call.
fn g<S: Indexed<K, T>, K: Domain, T>(self: S) -> yields K:
    for k in self.keys: yield k
fn f(s: Str):
    print(s[2..].g().collect())
    var t = s[1..]
    print(t.g().collect())
    t = s[3..]
    print(t.g().collect())
f(Str("abcab"))
