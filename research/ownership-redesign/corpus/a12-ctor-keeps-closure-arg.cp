// expect: ok
// idiom: A12
struct H:
    lt: ?((Int, Int) -> Bool) = None
    fn new(by: ?(Int -> Int) = None) -> lends H:
        if let f = by: return H(lt: Some((a, b) => f(a) < f(b)))
        H()
let h = H.new(by: x => -x)
print(1)
