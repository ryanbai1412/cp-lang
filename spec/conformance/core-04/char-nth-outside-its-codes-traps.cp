// expect: R0001 (checked)
// rule: 04.2.27
// input: "200\n"
// R04.2.27: `Char.nth(k)` outside `0..Char.count` traps before `Char`'s `Index` impl sees `k`.
let k: Int = read()
print(Char.nth(65), Char.nth(k)) // <- here
