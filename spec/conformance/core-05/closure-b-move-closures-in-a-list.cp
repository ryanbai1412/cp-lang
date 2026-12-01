// expect: ok, output "1 4 9"
// rule: 05.10.15
// gap: move closures (decision 768) are not implemented yet
fn tasks() -> List<() -> Int>:
    var out: List<() -> Int> = []
    for k in 1..=3:
        let sq = [k * k]
        out.push(move () => sq[0])
    out
print(tasks().map(t => t()).collect())
