// expect: ok, output "0 2"
// rule: 05.7.7
// The key of a written cell is read, not lent for writing.
var jump = [5, 5, 5]
for i in 0..3: jump[i] = i
print(jump[0], jump[2])
