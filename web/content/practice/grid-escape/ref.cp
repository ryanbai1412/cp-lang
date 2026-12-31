let (h, w): (1..=1000, 1..=1000) = read()
domain R = 0..h
domain C = 0..w
let grid: [R, C]Char = read()
let start = grid.find(c => c == 'S')!.key
let goal = grid.find(c => c == 'E')!.key
let p = bfs(c => [q for q in c.adj4 if grid[q] != '#'], [start])
print(p[goal] ?? -1)
