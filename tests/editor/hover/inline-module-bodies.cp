mod geo:
    pub const BASE: Int = 7
    pub struct P:
        pub x: Int
        y: Int
        pub fn sum(self) -> Int = self.‸1x + self.y
    pub fn twice(p: ‸3P) -> Int = p.‸2sum() * 2 + ‸4BASE
print(geo.twice(geo.P(x: 1, y: 2)))
// A fn in an inline `mod` is the program's own, so its body's type-dependent names, a field
// or a method, show what they name, as its types and consts do (R11.1.3).
// expect 1: P.x: Int
// expect 2: pub fn sum(self) -> Int
// expect 3: pub struct P
// expect 4: pub const BASE: Int = 7
// expect-diags: none
