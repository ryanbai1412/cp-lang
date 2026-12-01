// expect: ok, output "1 1\n2 2"
// rule: 07.9.13
// `a.max()!.key` is the spelling for argmax; std keeps `argmax`/`argmin` until entries land.
let a = [3, 9, 2, 9]
print(a.max()!.key, a.argmax()!)
print(a.min()!.key, a.argmin()!)
