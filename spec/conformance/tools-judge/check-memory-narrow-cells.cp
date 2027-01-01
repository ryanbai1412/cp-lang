// expect: exit 1
// rule: judge.7 03.1.9
// tool: check {case}
// file: cp.toml "[judge.small]\nextends = \"generic\"\nmemory_mb = 1\n"
// has: "E0904"
// has: "over the 1 MB limit on small: `a` 2 MB"
// judge: small
// A two-byte cell puts the last element two bytes over the profile limit.
var a: [0..524289]-1..=255 = 0
print(a[0])
