// expect: ok, output "5 3 YES 10"
// rule: 06.4.3
// `gen(r)` for a range value draws one of its positions: `lo..hi` stops before `hi`, and a stepped range draws a step.
let x = gen(1..=8)
print(gen(5..=5), gen(3..4), yes(1 <= x and x <= 8), gen(10..12 by 5))
