@!multitest

let n: Int = read()

domain I = 1..=n

let arr: [I]I = read()

print(arr.inverse().adjacent.map((a, b) => abs(a - b)).sum())
