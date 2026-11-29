// expect: ok, output "1\n2"
// rule: 04.8.10 08.1.4
// A free fn whose `self` is `[D]T` takes a list receiver, as a `[D]T` argument does.
print([1, 3, 5].first_gt(2)!)
print([1, 3, 5, 7].last_lt(6)!)
