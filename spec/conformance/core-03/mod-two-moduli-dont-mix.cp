// expect: E0606
// has: "`Mod<7>` does not implement `Add<Mod<11>>`"
// rule: 03.5.1
let a: Mod<7> = 3
let b: Mod<11> = 4
print(a + b) // <- here
