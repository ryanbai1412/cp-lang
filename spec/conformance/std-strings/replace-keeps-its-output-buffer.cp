// expect: ok, output "2048 abcdefg-"
// tool: run --steps 29000 {case}
// The result keeps the buffer `replace` wrote: three replaces over 2048 chars fit 29000 steps
// (about 23000). Returning `Str(out)` converted it, a second copy, and took about 35000.
var s = "abcdefg "
for _ in 0..8: s = s + s
var r = ""
for _ in 0..3: r = s.replace(" ", "-")
print(r.len, r.window(0, 8))
