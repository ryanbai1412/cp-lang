// expect: ok, output "256 abcdefg"
// tool: run --steps 40000 {case}
// Each word moves into the result: four splits of 2048 chars fit 40000 steps (about 32000).
// Building each word as `Str(cur)` converted it, a second copy, and took about 49000.
var s = "abcdefg "
for _ in 0..8: s = s + s
var n = 0
for _ in 0..3: n = s.split_whitespace().len
print(n, s.split_whitespace()[0])
