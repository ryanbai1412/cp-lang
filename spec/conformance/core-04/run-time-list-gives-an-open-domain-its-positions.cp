// expect: ok, output "0 2 0 3 4"
// rule: 04.8.10 04.4.30
// A list only the run knows the length of, passed where a generic `[D]T` leaves `D` open, gives
// `D` its positions `0..len`, as a literal of `n` elements gives it `0..n`.
fn ends<D>(xs: [D]Int) -> (D, D):
    let keys = xs.keys.collect()
    (keys[0], keys[keys.len - 1])
let n = 3
let (a, b) = ends([i * i for i in 0..n])
let ys = [7, 8, 9, 10]
let (c, d) = ends(ys)
print(a, b, c, d, ys.len)
