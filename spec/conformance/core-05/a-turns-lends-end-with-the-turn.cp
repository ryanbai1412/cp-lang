// expect: ok, output "3\n3"
// rule: 05.9.2
// `row` lends `w` for one turn only: the next turn's `w` is a new list, written under no lend.
for k in 0..2:
    let w = [[1, 2] for _ in 0..3]
    let wneg = [[-x for x in row] for row in w]
    print(wneg.len)
