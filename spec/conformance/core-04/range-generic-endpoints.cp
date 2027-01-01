// expect: ok, output "2 YES"
// rule: 04b.1.5
// `r.start` / `r.end` on a `Range<D>` over a generic domain `D` are cuts of that same domain.
domain V = 0..5
fn width<D: Domain>(r: Range<D>) -> Int = r.end.ord - r.start.ord
fn ordered<D: Domain>(r: Range<D>) -> Bool = r.start <= r.end
print(width(V(1)..V(3)), yes(ordered(V(1)..V(3))))
