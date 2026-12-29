// expect: ok, output "YES"
// rule: 08.3.3
// A law reads an optional fn field and falls back to a lambda with `??`: the fallback joins
// the value read, never the field's own set, so `laws_hold` builds with no caller storing it.
struct A:
    h: ?(Int -> Bool) = None
    law p(x: Int) = (h ?? (_ => false))(x) or true
print(yes(laws_hold(A(), [1, 2])))
