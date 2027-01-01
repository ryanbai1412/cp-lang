// expect: ok, output "YES 2 1\nNO 2\n4 8\nYES\n1 2\n8"
// rule: 01.10.1
// input: "8\n"
let n: 3..=100000 = read()

var filters = 0
var calls = 0

fn keep(i: Int) -> Bool:
    filters += 1
    i > 0

fn hit(i: Int) -> Bool:
    calls += 1
    i == 1

print(yes(any(hit(i) for i in 0..n if keep(i))), filters, calls)
calls = 0
print(yes(all(not hit(i + j) for i in 0..n, j in 0..3)), calls)
calls = 0
print(count(hit(j) for i in 0..n if i % 2 == 0, j in 0..2), calls)

// A free extension can also finish before the tail, which would trap.
fn first_test<S: Seq<T>, T>(self: S, p: T -> Bool) -> Bool:
    for x in self: return p(x)
    false
print(yes(first_test(1 / (1 - i) == 1 for i in 0..n if i >= 0)))

// The key of the matching test still names both bindings.
let matched = find(i + j == 3 for i in 0..n, j in 0..3)!
print(matched.key.0, matched.key.1)

// Constructing the unused (row, i) key here would copy n cells n times.
let rows = [List.filled(n, 0)]
print(count(row[i] == 0 for row in rows, i in 0..n))

// A concrete list receiver needs the collection for indexing.
fn last_test(self: List<Bool>, p: Bool -> Bool) -> Bool = p(self[self.len - 1])
trait FirstTest:
    @free_form
    fn check_first(self, p: Bool -> Bool) -> Bool
impl FirstTest for List<Bool>:
    fn check_first(self, p: Bool -> Bool) -> Bool = p(self[0])
assert last_test(i > 1 for i in 0..4 if i > 0)
assert check_first(i == 1 for i in 0..4 if i > 0)
