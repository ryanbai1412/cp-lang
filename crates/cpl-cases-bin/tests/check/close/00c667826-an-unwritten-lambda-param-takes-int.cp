// 00c667826: an unwritten lambda parameter whose type is a type parameter nothing fixes is an
// `Int` once the body's defaults are in, never an unknown read as the error: the empty list
// fixes no `E`.
fn count<E>(items: List<E>, keep: E -> Bool) -> Int where E: Clone:
    var n = 0
    for e in items:
        if keep(e):
            n += 1
    n
fn pick<E>(v: Int, ok: E -> Bool) -> Int = if ok(E.nth(v)): 1 else: 0
fn main():
    let a = count([], keep: e => true)
//                          ^^^^^^^^^ (Int) -> Bool
//                ^^ std.list.List<Int>
    let b = pick(0, f => true)
//                  ^^^^^^^^^ (Int) -> Bool
    print(a, b)
main()
