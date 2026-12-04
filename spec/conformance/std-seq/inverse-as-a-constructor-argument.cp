// expect: ok, output "2 0"
// rule: 07.1.6
// `a.inverse()` of a `[Pos]Pos` parameter fills a struct field like any other `[Pos]Pos`.
domain Pos = 0..3
struct Row(val: [Pos]Pos, at: [Pos]Pos)
fn row(a: [Pos]Pos) -> Row = Row(a.clone(), a.inverse())
let r = row([Pos] p => Pos((Int(p) + 1) % 3))
print(r.at[Pos(0)].ord, r.at[Pos(1)].ord)
