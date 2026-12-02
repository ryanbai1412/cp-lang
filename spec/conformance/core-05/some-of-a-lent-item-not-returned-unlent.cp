// expect: E0603
// rule: 05.7.2 05.7.8
// Without `lends`, `Some(x)` of a lent item can't be returned.
fn first_long(xs: List<Str>) -> ?Str:
    for x in xs:
        if x.len > 1: return Some(x) // <- here
    None
print(first_long(["a", "bb"])!)
