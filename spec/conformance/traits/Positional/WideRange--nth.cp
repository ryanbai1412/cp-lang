// expect: ok, output "6 4"
// engines: next
print((I128(0)..I128(10) by 3).nth(2), (U64(3)..=U64(6)).nth(1))
