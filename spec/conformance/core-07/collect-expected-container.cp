// expect: ok, output "2 3 1 3 1 3 2 5 4"
// rule: 07.8.1
let values = [3, 1, 3]
let unique: Set<Int> = values.map(x => x).collect()
let repeated = values.map(x => x).collect()
let fixed: [3]Int = values.map(x => x).collect()
let m: Map<Int, Int> = [3, 4, 5].map(x => (x % 2, x)).collect()
print(unique.len, repeated.len, repeated[1], fixed[0], fixed[1], fixed[2], m.len, m[1], m[0])
