// Source: SAC '22 Code Challenge 4 Junior P3, https://dmoj.ca/problem/sac22cc4jp3
// limits: 1000 ms, 256 MB
// Problem: n <= 1e5 points (x, y) off the origin, |x|, |y| <= 1e9, and a whole angle A in
//   0..=359 degrees. Print the 1-based index of the point whose direction from the origin
//   is closest to A; the closest is at least 1e-4 closer than any other.
// Solution: take each direction with atan2 in degrees; the gap to A is the short way round
//   the circle, min(t, 360 - t) with t the difference reduced into 0..360. The first point with
//   the smallest gap wins. O(n).
// original: corpus/submissions/4416076.cpp
// Bounds: n: 1..=1e5; aim: 0..=359; x, y: -1e9..=1e9
use real.float.{PI}

let n: 1..=1e5 = read()
let aim: 0..=359 = read()
domain Point = 1..=n
// the angle between direction `d` and the aim, in degrees, 0..=180
fn gap(d: F64) -> F64:
    let turn = abs(d - F64(aim))  // 0..540: atan2 gives -180..=180
    let within = if turn >= 360.0: turn - 360 else: turn
    min(within, 360 - within)

var (best, at) = (F64(361), Point.first!)
for p in Point:
    let (x, y): (-1e9..=1e9, -1e9..=1e9) = read()
    let g = gap(atan2(F64(y), F64(x)) * 180 / PI)
    if g < best: (best, at) = (g, p)
print(at)
