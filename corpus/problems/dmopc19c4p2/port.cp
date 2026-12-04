// Source: DMOPC '19 Contest 4 P2 (Pleasant Present), https://dmoj.ca/problem/dmopc19c4p2
// limits: 1000 ms, 256 MB
// Problem: an n x n grid, n <= 15, where all but 2 cells hold magnets; a marble starts on one
//   of the empty cells. Each second either the marble moves into the adjacent empty cell or a
//   magnet slides into it. Print the fewest seconds to get the marble to the goal cell.
// Solution: the state is (marble cell, hole cell), the 15 puzzle with one tile that matters.
//   A move slides the hole one step, swapping with the marble when it is the neighbour. BFS
//   over the n^4 states, stopping at the nearest state with the marble on the goal.
// original: corpus/submissions/5323330.cpp
// Bounds: n: 2..=15; marble.0, marble.1, goal.0, goal.1, empty.0, empty.1: 1..=n
let n: 2..=15 = read()
domain Row = 1..=n
domain Col = 1..=n
domain Cell = (Row, Col)
domain State = (marble: Cell, hole: Cell)
let marble: Cell = read()
let goal: Cell = read()
let empty: [2]Cell = read()
let hole = if marble == empty[0]: empty[1] else: empty[0]
fn moves(s: State) -> yields State:
    for h in s.hole.adj4:
        yield if h == s.marble: (marble: s.hole, hole: s.marble) else: (marble: s.marble, hole: h)
let dist = bfs(moves, from: [(marble:, hole:)], until: s => s.marble == goal)
print(min(d for h in Cell if let d = dist[(marble: goal, hole: h)])!)
