// A list literal never closed is parse damage: its unfixed element type is that damage's, and nothing more is said (check.md 4.3).
let n = 3
let kids = [
//         ^ E0101
