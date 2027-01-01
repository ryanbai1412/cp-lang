// expect: E0207
// rule: 11.1.4
// An implementation gives its methods the visibility of the trait.
mod m:
    pub struct P(x: Int)
    trait Hidden:
        fn secret(self) -> Int
    impl Hidden for P:
        fn secret(self) -> Int = self.x
    pub fn make() -> P = P(x: 7)
    pub fn peek(p: P) -> Int = p.secret()
let p = m.make()
print(m.peek(p))
print(p.secret()) // <- here
