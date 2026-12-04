// expect: ok, output "2048 YES"
// tool: run --steps 22000 {case}
// `clone` copies the characters once: four clones of 2048 chars fit 22000 steps (about 18500).
// `Str(a.chars)` converted them instead, a char-by-char rebuild, and took about 26800.
var s = "abcdefg "
for _ in 0..8: s = s + s
var c = ""
for _ in 0..4: c = s.clone()
print(c.len, yes(c == s))
