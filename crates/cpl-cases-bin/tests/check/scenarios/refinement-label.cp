// A labelled refinement `T(label: R)` names `T`'s `@get` member `label`: `len` in
// `Str(len: 1..=n)` is `Str.len`, found by member lookup on `Str`.
// owed: K7 (6.1 resolve(item) resolves labels; today the label resolves nothing)
fn longest(n: Int):
    let s: Str(len: 1..=n) = read()
//             ^^^ resolves method Str.len
    print(s.len)
//          ^^^ resolves method Str.len

longest(3)
