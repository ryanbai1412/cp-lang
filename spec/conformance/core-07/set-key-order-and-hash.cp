// expect: ok, output "YES YES YES 9"
// rule: 07.12.9 08.1.5
let prefix = Set([1, 2])
let left = Set([3, 1, 2])
var right = Set([2, 1, 4, 3])
right.remove(4)
let later = Set([1, 4])
var table = HashMap<Set<Int>, Int>()
table[left] = 9
print(yes(prefix < left), yes(left < later), yes(left == right), table[right])
