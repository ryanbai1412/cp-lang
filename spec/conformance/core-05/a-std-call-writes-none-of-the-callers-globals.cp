// expect: ok, output "6 3"
// rule: R05.6.1
// `rebase` builds a view with a domain of its own. Its body's slots are not the program's
// globals, so the call writes nothing of the caller and `w`, which borrows `a`, stays usable.
let a = [5, 6, 7, 8]
let w = a[1..]
print(w.rebase.nth(0), w.rebase.len)
