// expect: ok, output "0 1 0 1 0 1\n0 1 2 0 1 2 0 1 2 3 4"
// rule: 06.3.3 07.6.2
// A call of a block-local generator held as a value saves its argument, reruns from the start
// on each walk, and a `return` in its body ends the walk.
fn demo(stop: Int) -> Str:
    fn upto(k: Int) -> yields Int:
        for i in 0..k:
            if i == stop: return
            yield i
    let g = upto(3)
    let a = [x for x in g]
    let b = [x for x in g]
    let c = [x for x in upto(5)]
    "{a} {b} {c}"
print(demo(2))
print(demo(9))
