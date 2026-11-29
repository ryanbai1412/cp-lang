// expect: ok, output "1 -1 1"
// rule: 05.7.7
// `p`'s lend of `m` ends at its last use (R7), here `p == 0`: `gone` is a Bool and holds
// nothing of `p`, so `m.remove(k)` runs after the cell is written back, and key 2 keeps its 1.
struct W:
    var m: HashMap<Int, Int>
    pub fn add(mut self, k: Int, d: Int):
        let p = mut m[k]
        p += d
        let gone = p == 0
        if gone: m.remove(k)

var w = W(HashMap<Int, Int>())
w.add(1, 1)
w.add(2, 1)
w.add(1, -1)
print(w.m.get(2) ?? -1, w.m.get(1) ?? -1, w.m.len)
