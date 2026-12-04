// expect: E0303
// rule: R12.13.4
// has: "`pop` with 1 argument is spelled `remove`: `a.remove(0)`"
// Python's `a.pop(i)` names `List`'s `remove`, which std's `@aka(pop, args: 1)` marks, while
// `a.pop()` with no argument is still `pop`.
var a = [1, 2, 3]
print(a.pop()!)
a.pop(0)  // <- here
print(a)
