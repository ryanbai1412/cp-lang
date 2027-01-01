// expect: E0207
// rule: 11.1.4
mod m:
    pub struct P(x: Int)
    trait Hidden:
        fn secret() -> Int = 7
    impl Hidden for P
use m.{P}
print(P.secret()) // <- here
