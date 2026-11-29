// expect: ok, output "ok"
// brute: transform
// `IndexOp.transform`, the path `convolve` takes for an op, against the op itself: each op whose
// `transform` names a fast path indexes every pair of masks below 16 exactly as that op does,
// and a lambda keeps the default `Loop`.
use std.ntt.{IndexOp, Transform}
fn agrees<O: IndexOp>(on: O, t: Transform, f: (Int, Int) -> Int) -> Bool:
    if on.transform != t: return false
    for i in 0..16:
        for j in 0..16:
            if on.at(i, j) != Some(f(i, j)): return false
    return true
let ok = agrees(+, Transform.Linear, (i, j) => i + j) and agrees(^, Transform.Xor, (i, j) => i ^ j) and agrees(|, Transform.Or, (i, j) => i | j) and agrees(&, Transform.And, (i, j) => i & j) and agrees((i, j) => i * j, Transform.Loop, (i, j) => i * j)
print(if ok: "ok" else: "bad")
