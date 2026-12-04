// here: 4
// Where an argument goes, `&a` is a `mut` argument (the `changes` row); elsewhere the `&` goes.
let a = 1
let b = 2 * &a  // <- here
print(b)
