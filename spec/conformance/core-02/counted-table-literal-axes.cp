// expect: ok, output "0 1 2\n10 11 12\n12\n0"
// rule: 02.8.1
let grid: [2, 3]Int = [2, 3] (r, c) => 10 * r + c
print(grid)
print(grid[1, 2])
let empty = [0] i => i
print(empty.len)
