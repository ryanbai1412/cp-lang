// A generator of tests over an error takes its element as that error: nothing more is said (check.md 4.3).
let xs = nope
//       ^^^^ E0201
print(all(x > 1 for x in xs))
