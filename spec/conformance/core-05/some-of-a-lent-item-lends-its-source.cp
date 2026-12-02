// expect: ok, output "bb"
// rule: 05.7.2 05.9.2
// `Some(x)` of a lent item lends what the item does, so a `lends` fn may return it.
fn longest(xs: List<Str>) -> lends ?Str:
    var best: ?Str = None
    for x in xs:
        if best == None or x.len > best!.len: best = Some(x)
    best
print(longest(["a", "bb"])!)
