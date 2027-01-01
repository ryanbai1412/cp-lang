// expect: ok, output "ok"
// rule: 04.2.9 04.2.27 04.4.32
// Compare the cursor with independent ordinal decoding at every starting
// column, across row breaks and on walks that skip or reverse cells.
struct Back(code: Int)
impl Index for Back:
    let count = 3
    @get fn ord(self) -> Int = 2 - code
    fn nth(k: Int) -> Back = Back(2 - k)

domain Col = 7..=10
type Cell = (Back, Col)
for start in 0..=Cell.count:
    for step in 1..=6:
        let part = Cell.all.drop(start).step(step)
        for walk in [part, part.rev]:
            var i = 0
            for p in walk:
                let want = walk.nth(i)
                assert p.0.code == want.0.code and p.1 == want.1
                i += 1
            assert i == walk.len
print("ok")
