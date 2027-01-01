use std.rand.Rng
let (stressSeed, stressCount): (Int, Int) = read()
let stressCuts: [stressCount]Int = read()
var stressRng = Rng(stressSeed)
var stressIndex = 0
fn draw(lo: Int, hi: Int) -> Int:
    let x = stressRng.int(lo, hi)
    let i = stressIndex
    stressIndex += 1
    if i >= stressCount or stressCuts[i] == 0: return x
    let target = if lo > 0: lo else: if hi < 0: hi else: 0
    if stressCuts[i] == 1: return target
    target + (x - target) / 2
// Generator body
let n = draw(1, 8)
print(n)
print([n] i => draw(1, 9))
