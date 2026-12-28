// A parameter with no type is `<error>` in its body, explained by its declaration's own diagnostic, not one the body says (check.md 4.1 `Cause::Said`).
fn g(a: Int, b) -> Int:
//           ^ E0204
    let c = b
    return a

print(g(1, 2))
