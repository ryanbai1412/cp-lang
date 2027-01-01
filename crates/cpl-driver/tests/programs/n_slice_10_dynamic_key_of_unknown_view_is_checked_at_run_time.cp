// expect: R0101
// rule: R07.4.5
// input: "1"
// A view whose keys the checker does not know checks a dynamic key as it runs.
let xs = [5, 6, 7, 8]
let lo = read<Int>()
let w = xs[lo..4]
print(w[lo + 1], w[lo + 2])
print(w[lo - 1]) // <- here
