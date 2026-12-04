// expect: ok, output "4 4 0"
// engines: next
print((U64(3)..=U64(6)).len, (I128(0)..I128(10) by 3).len, (U64(5)..U64(5)).len)
