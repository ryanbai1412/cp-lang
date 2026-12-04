// expect: ok, output "0 999999 0 999999 999999 0"
// rule: 07.11.1
// `sort` merges runs, skipping runs already in order: 1e6 elements in order, reversed and
// scattered. In C++ under the case flags this takes 4.4 s; the heap sort it replaced took 13.3 s.
// At -O2, 4 rounds of a sort(by:) and a keys.sorted(by:) of 1e6: merge 2.7 s, heap 7.5 s, g++ std::stable_sort 0.16 s.
let n = 1000000
var up = [0..n] i => i
up.sort()
var down = [0..n] i => n - 1 - i
down.sort()
var mixed = [0..n] i => (i * 7919) % n
mixed.sort(by: x => -x)
print(up[0], up[n - 1], down[0], down[n - 1], mixed[0], mixed[n - 1])
