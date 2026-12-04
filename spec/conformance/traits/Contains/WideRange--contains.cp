// expect: ok, output "YES NO NO YES"
// engines: next
// Its end is held wider than its values, so `..=U64(-1)` holds `U64`'s greatest value.
let r = I128(0)..I128(10) by 3
print(yes(I128(9) in r), yes(I128(10) in r), yes(I128(4) in r), yes(U64(-1) in U64(0)..=U64(-1)))
