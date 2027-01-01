// expect: E0303
domain R = 0..2
domain C = 0..3
let a: [R, C]Int = [R, C] (r, c) => 1 + 3 * Int(r) + Int(c)
let p = Prefix<R, C, Int>(a)
print(p.fold(0..=1)) // <- here
