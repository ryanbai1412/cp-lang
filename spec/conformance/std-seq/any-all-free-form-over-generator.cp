// expect: ok, output "YES NO YES YES NO"
// rule: 07.9.4
// `any`/`all` are Seq defaults marked @free_form, so `any(g)` over a generator argument is
// `g.any(..)`: it reads a range's ints and a tuple pattern's fields at their own types.
let f = [(2, 1), (3, 2), (5, 1)]
print(
    yes(any(i * i > 10 for i in 0..5)),
    yes(all(i < 3 for i in 0..5)),
    yes(any(e > 1 for (_, e) in f)),
    yes(all(p.0 > p.1 for p in f)),
    yes([1, 2].any(x => x > 2)),
)
