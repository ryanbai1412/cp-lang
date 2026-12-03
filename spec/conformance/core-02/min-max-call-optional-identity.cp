// expect: ok, output "3 3 -1 3\n7 2\n9 2"
// rule: 02.4.6
// The `min` and `max` calls of `?T`, as `min=` does, take `None` as the identity on either
// side, two values or more; on `Ord` values they are unchanged.
let none: ?Int = None
let three: ?Int = Some(3)
print(min(none, three) ?? -1, max(three, none) ?? -1, min(none, none) ?? -1, max(Some(2), none, three) ?? -1)
var later: ?Int = None
for r in [4, 7, 5]: later = max(later, Some(r))
print(later ?? -1, min(none, Some(2), none) ?? -1)
print(max(4, 9, 2), min(4, 9, 2))
