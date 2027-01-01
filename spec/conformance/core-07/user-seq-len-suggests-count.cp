// expect: E0203
// rule: 12.13.1
// has: "Evens(7).count()"
struct Evens(n: Int)
impl Seq<Int> for Evens:
    fn iter(self) -> yields Int:
        for i in 0..n:
            if i % 2 == 0: yield i
print(Evens(7).len) // <- here
