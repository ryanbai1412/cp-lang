// An `Int` beside a `Str` under `+` is E0309, as `Str + Int` is, not an unbuilt operator.
fn f(a: Int) -> Int = a + "s"
//                    ^^^^^^^ E0309
print(f(1))
