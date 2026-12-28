// `=` for `:` in a parameter leaves it `<error>`, explained by nothing the body says (check.md 4.1 `Said { layer: Items }`).
fn covers(k: Int, t = Int) -> Int:
//                ^ E0204
    return k + t

print(covers(1, 2))
