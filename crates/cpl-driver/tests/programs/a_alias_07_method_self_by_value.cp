// expect: ok, output "1 5"
// rule: same as alias_01
// A method taking a copy of the receiver while a closure passed in writes the receiver's global
// (R10: the global itself can't be the receiver of a call whose closure writes it).
struct S:
    var xs: List<Int>
    fn first_after(self, k: () -> Int) -> Int:
        let n = k()
        xs[0] * 1 + n * 0
var s = S([1, 2, 3, 4])
fn go() -> Int:
    s.clone().first_after(() => { s.xs.push(5); 0 })
print(go(), s.xs.len)
