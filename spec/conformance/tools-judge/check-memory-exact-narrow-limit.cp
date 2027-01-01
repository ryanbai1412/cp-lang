// expect: ok
// rule: judge.7 03.1.9
// tool: check {case}
// file: cp.toml "[judge.small]\nextends = \"generic\"\nmemory_mb = 1\n"
// judge: small
// The unsigned byte array fits exactly at the judge's limit.
var a: [0..1048576]0..=255 = 0
print(a[0])
