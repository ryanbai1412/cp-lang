// expect: ok, output "3 4 5 6 3 4 5 6"
// engines: next
// A wide range prints its values, one gap apart (R10.3).
let r = U64(3)..=U64(6)
print(r, "{r}")
