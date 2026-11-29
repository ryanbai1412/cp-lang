// expect: ok, output "0 1 3 9223372036854775807 9223372036854775806"
// rule: 01.8.4
// `0..` runs to `Int.MAX`, past its last position, so it holds `Int.MAX` positions.
let r = 0..
print(r.first!, if r.contains(5): 1 else: 0, r.nth(3), r.len, r.last!)
