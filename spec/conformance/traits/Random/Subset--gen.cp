// expect: ok, output "YES"
// engines: next
domain B = 0..5
let s = gen<Subset<B>>()
print(yes((s & Subset<B>.full) == s))
