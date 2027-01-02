// expect: ok, output "0 1"
// rule: 08.2.11
// An unwritten lambda parameter whose type is a type parameter nothing fixes is an `Int` once the body is checked, never an unknown: the empty list fixes no `E`.
fn count<E>(items: List<E>, keep: E -> Bool) -> Int where E: Clone:
    var n = 0
    for e in items:
        if keep(e):
            n += 1
    n
fn pick<E: Domain>(v: Int, ok: E -> Bool) -> Int = if ok(E.nth(v)): 1 else: 0
print(count([], keep: e => true), pick(0, e => true))
