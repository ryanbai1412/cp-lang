// expect: ok, output "37 38 39 34 35 36 31 32 33 28 29 30 25 26 27 22 23 24 19 20 21 16 17 18 13 14 15 10 11 12 7 8 9 4 5 6 1 2 3 0\n36 37 38 39 32 33 34 35 28 29 30 31 24 25 26 27 20 21 22 23 16 17 18 19 12 13 14 15 8 9 10 11 4 5 6 7 0 1 2 3"
// rule: 07.11.1
// An item that goes before its run's head shifts the run with no comparison per step; one that
// ties the head stays after it, so descending runs full of ties still sort stably.
var a = [0..40] i => (39 - i) / 3
print(a.keys.sorted(by: i => a[i]))
var b = [0..40] i => i
b.sort(by: x => -(x / 4))
print(b)
