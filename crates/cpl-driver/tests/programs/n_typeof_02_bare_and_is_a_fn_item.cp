// expect: ok, output "7"
// rule: R01.5.7 R08.1.10 R08.1.11
// Bare `and` names the eager fn, so a bound on that item picks its impl.
trait L:
    fn z(self) -> Int
impl L for type_of(and):
    fn z(self) -> Int = 7
fn tag<M: L>(m: M) -> Int = m.z()
print(tag(and))
