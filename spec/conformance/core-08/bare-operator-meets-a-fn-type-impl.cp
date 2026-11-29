// expect: ok, output "6 -1 5"
// rule: 08.1.9
// A bare operator given where a bound is met by a fn-type impl, and by no `@from_op` struct, is
// the fn it is written as, typed by that impl as a lambda is: `+` is an `(Int, Int) -> Int`.
trait Lab:
    fn lab(self) -> Int

impl Lab for (Int, Int) -> Int:
    fn lab(self) -> Int = self(2, 3)

fn f<O: Lab>(o: O) -> Int = o.lab()
fn mul(a: Int, b: Int) -> Int = a * b

print(f(mul), f(-), f(+))
