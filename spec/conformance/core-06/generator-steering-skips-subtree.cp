// expect: ok, output "5 8 4 2"
// rule: 06.3.4 07.6.3 05.9.2
// A loop body steers a generator through its item; a predicate reads its item as a plain
// parameter (R3), so the `prune` it calls on its own `.clone()` reaches no walk and
// `filter` visits all 8.
var seen = 0
for s in [1, 2, 3].subsequences():
    seen += 1
    if s.items == [1]: s.prune()

var visits = 0
let kept = [1, 2, 3].subsequences().filter(s => { visits += 1; s.items.len <= 1 or { var c = s.clone(); c.prune(); false } }).count(s => true)

struct Step(v: Int, var pruned: Bool = false):
    fn prune(mut self):
        pruned = true

fn walk() -> yields Step:
    for i in 1..=5:
        var st = Step(i, false)
        yield st
        if st.pruned: return

var custom = 0
for st in walk():
    custom += 1
    if st.v == 2: st.prune()

print(seen, visits, kept, custom)
