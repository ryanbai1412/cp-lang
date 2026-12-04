// Source: IOI 2013 Day 2 P4, Cave, https://dmoj.ca/problem/ioi13p4
// limits: 1000 ms, 32 MB
// Problem: interactive: N switches (N <= 5000), each up or down, each wired to a different
//   door of N doors in a row; a door is open iff its switch is in its hidden correct position.
//   tryCombination(S) returns the first closed door (or -1); within 70 000 calls, find every
//   switch's correct position and its door, then call answer(S, D).
// Solution: Settle doors 0, 1, ... in order, holding settled switches in their open position.
//   For door d, one query with every free switch up shows which position opens d; then binary
//   search on k, setting the first k free switches to that position and the rest to the other,
//   for the smallest k that opens d: its k-th free switch is d's. At most 1 + 13 queries per
//   door, O(N^2 log N) time.
// The judge sends N, answers each `try S` with the first closed door (or -1) and takes
//   `answer S D` (interactor.py).
// original: corpus/submissions/4687973.cpp
// Bounds: n: 1..=5000
let wire = Wire()
let n: 1..=5000 = read()
domain Switch = 0..n
domain Door = 0..n

fn try_combination(s: [Switch]0..=1) -> ?Door:
    let first: Int = wire.ask("try {List(s)}")
    Door.at(first)

fn explore_cave() -> ([Switch]0..=1, [Switch]Door):
    // s is the next try: settled switches stay in their open position, and
    // `opens` sets only the free ones.
    var s: [Switch]0..=1 = 0
    var door: [Switch]?Door = None
    for d in Door:
        let free = [w for w in Switch if door[w] == None]
        let m = free.len
        fn opens(k: Int, to: 0..=1) -> Bool:
            for (j, w) in free.items: s[w] = if j < k: to else: 1 - to
            if let first_closed = try_combination(s): first_closed > d else: true
        // Which position opens door d, then which free switch carries it.
        let to = if opens(m, 0): 0 else: 1
        let k = (1..=m).first_true(k => opens(k, to))!
        s[free[k - 1]] = to
        door[free[k - 1]] = Some(d)
    (s, [Switch] w => door[w]!)

let (found_open, found_door) = explore_cave()
print("answer", found_open, found_door)
