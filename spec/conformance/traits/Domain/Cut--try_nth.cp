// expect: ok, output "4 1 1"
// engines: next
// `D.try_nth(k)`: the position `k` steps into the walk, or `None` past either end (R04.2.32).
domain P = 0..4
fn bit(x: Bool) -> Int = if x: 1 else: 0
print(Cut<P>.try_nth(4)!.ord, bit(Cut<P>.try_nth(5) == None), bit(Cut<P>.try_nth(-1) == None))
