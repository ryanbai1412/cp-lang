type Event = (team: Char, points: Int)
fn change(e: Event) -> Int:
    match e.team:
        'A' => e.points
        _ => -e.points
let n: 1..=2e5 = read()
var lead = 0
for _ in 0..n:
    let e: Event = read()
    lead += change(e)
print(lead)
