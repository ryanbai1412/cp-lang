// expect: E0302
// rule: R07.9.9
// An entry reads as its value, never its key: `a[a.max()!]` indexes by a `Char`, a mismatch, and
// the fix names `.key`.
let a = ['b', 'd', 'a']
print(a[a.max()!]) // <- here
