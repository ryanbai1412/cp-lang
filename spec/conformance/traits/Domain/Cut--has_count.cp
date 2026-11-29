// expect: ok, output "1 0 0 1"
// engines: next
// A cut of a counted domain has a count; `Int`, and so its cuts, have none (R04b.1.5).
domain P = 0..4
fn bit(x: Bool) -> Int = if x: 1 else: 0
print(bit(Cut<P>.has_count), bit(Cut<Int>.has_count), bit(Int.has_count), bit(P.has_count))
