// expect: ok, output "3 1 200 7"
// rule: std.seq.compress
// separate calls to a wrapper returning compress() get distinct fresh domains
fn wrap(a: List<Int>) -> (domain C, Compressed<C, Int>):
    compress(a)

let (domain Dwa, wa) = wrap([100, 200, 300])
let (domain Dwb, wb) = wrap([7])
print(Dwa.count, Dwb.count, wa.get(wa.index_of(200)), wb.get(wb.index_of(7)))
