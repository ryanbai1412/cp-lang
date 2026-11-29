// expect: ok, output "9 2 1\n104\n2"
// rule: 06.4
// A `for` of several clauses runs as the nested `for`s it folds to: `continue` and
// `break` are the innermost clause's, `else:` runs when the outermost loop did not
// break, and a labelled `break` from an inner clause leaves the loop it names.
var n = 0
var li = 0
var lj = 0
for i in 0..4, j in 0..4 if j != i:
    if j == 3: continue
    n += 1
    if i == 2 and j == 1:
        li = i
        lj = j
        break
print("{n} {li} {lj}")
var e = 0
for i in 0..2, j in 0..2:
    e += 1
else:
    e += 100
print(e)
var s = 0
'out: for k in 0..3:
    for i in 0..3, j in 0..3:
        if j == 2: break 'out
        s += 1
print(s)
