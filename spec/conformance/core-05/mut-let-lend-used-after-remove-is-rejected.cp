// expect: E0601
// rule: 05.7.7
// `p` is used after `m.remove(k)`, so the lend is alive at the remove: `m` can't be touched
// except through `p` (R7).
struct W:
    var m: HashMap<Int, Int>
    pub fn add(mut self, k: Int, d: Int):
        let p = mut m[k]
        p += d
        m.remove(k)
        p += 1

var w = W(HashMap<Int, Int>())
w.add(1, 1)
print(w.m.len)
