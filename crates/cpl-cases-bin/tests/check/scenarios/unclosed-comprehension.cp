// A comprehension never closed is parse damage: its unfixed element type is that damage's, and nothing more is said, not even what the cut-off `for` wants (check.md 4.3, S1).
fn replay(n: Int):
    let kids = [v for part // cut here
//             ^ E0101
let m = 1
