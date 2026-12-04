// expect: ok, output "50 30"
// engines: next
// `s.step(k)[i]` reads source key `i`.
let s = [10, 20, 30, 40, 50].step(2)
print(s[4], s[2])
