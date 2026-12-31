// expect: ok, output "32"
// rule: 07.1.6
// The mapped list supplies a finite run of Int keys.
let xs = [5, 9, 2]
let pre = xs.map(x => x * 2).scan(+)
print(pre.all)
