// expect: ok, output "3 1 1 2"
// rule: 06.3.4 05.9.2
// A steered item taken whole by the loop is a copy: the generator still reads what the loop
// left in its own item, and the taken one keeps its value.
struct Pick(items: List<Int>, var stop: Bool = false):
    fn halt(mut self):
        stop = true

fn picks() -> yields Pick:
    var cur: List<Int> = []
    for i in 1..=5:
        cur.push(i)
        let p = Pick(cur.clone())
        yield p
        if p.stop: return

var kept: List<Pick> = []
for p in picks():
    kept.push(p)
    if p.items.len == 3: p.halt()
print(kept.len, kept[0].items.len, kept[0].items[0], kept[1].items.len)
