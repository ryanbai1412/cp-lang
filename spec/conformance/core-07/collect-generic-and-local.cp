// expect: ok, output "own abc"
// rule: 07.8.1
struct Words
fn collect(self: Words) -> Str = "own"
fn word<S: Seq<Char>>(s: S) -> Str = s.collect()
let own: Str = Words().collect()
print(own, word("abc"))
