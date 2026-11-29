// expect: ok, output "3 1"
// rule: R05.5.3
// A method of a struct over a fn's local domain is copied with that domain's bound as a capture; its result lends the parameters its signature names, `s`, not `self`.
struct G<V>:
    left: [V]Int
    var hits: Int
    fn levels(self, s: V) -> [V]?Int:
        var level: [V]?Int = None
        level[s] = left[s]
        level
    fn bump(mut self, level: [V]?Int, s: V) -> Int:
        hits += 1
        level[s] ?? 0
    pub fn run(mut self, s: V) -> Int:
        let level = self.levels(s)
        self.bump(level, s)
fn go(k: Int) -> (Int, Int):
    domain N = 0..k + 2
    var g = G<N>(left: [N] v => v.ord + 2, hits: 0)
    (g.run(N(1)), g.hits)
let (a, b) = go(1)
print(a, b)
