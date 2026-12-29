// A comprehension never closed is parse damage: its unfixed element type is that damage's, and nothing more is said (check.md 4.3).
fn replay(n: Int):
    let kids = [v for part // cut here
//             ^ E0101
//                        ^ E0103
let m = 1
