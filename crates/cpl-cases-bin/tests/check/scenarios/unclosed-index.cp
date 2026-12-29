// An index never closed is parse damage: what its read leaves open is that damage's, and nothing more is said (check.md 4.3).
let walls = [(1, 2), (3, 4)]
for w in 0..2:
    let (u, v) = walls[
//                    ^ E0101
