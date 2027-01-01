// expect: ok, output "YES 0 13 28 11 2 29"
// input: "5\n"
// rule: 06.4.3
// The first draw includes bit 63. The empty mask still consumes the second
// word, then the runtime alias and each array cell use one word apiece.
domain Wide = 0..64
domain Empty = 0..0
let k = read<Int>()
domain K = 0..k
type Mask = K.subsets
let wide = gen<Subset<Wide>>()
let empty = gen<Subset<Empty>>()
let one: Mask = gen()
let many = gen<[4]Mask>()
print(yes(Wide(63) in wide), empty.len, one, many)
