// expect: ok, output "7 5 fast 4 1 fast 4 3 fast 4 2 fast\n7 6 loop"
// rule: std.ntt.convolve
// engines: next
// `convolve`'s `on:` picks its path through the op's own `IndexOp` impl: `+`, `^`, `|` and `&`
// each answer a `transform`, and a lambda takes the default `Loop`. Old cpl types a bare op as
// its own struct, so it doesn't meet `IndexOp`'s fn-type impl.
use std.ntt.{IndexOp, Transform}
fn shape<O: IndexOp>(on: O) -> Str:
    let loop = if on.transform == Transform.Loop: "loop" else: "fast"
    return "{on.len(4, 4)} {on.at(2, 3) ?? -1} {loop}"
print(shape(+), shape(^), shape(|), shape(&))
print(shape((i, j) => i * j))
