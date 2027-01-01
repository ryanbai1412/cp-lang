// expect: ok, output "10 10 5"
// input: "5\n"
let n: Int = read()
var appended: List<Int> = []
var resized: List<Int> = []
for i in 0..n:
    appended.extend([i])
    resized.resize(i + 1, i)
var rows: List<List<Int>> = []
rows.extend([[n]])
print(appended.sum(), resized.sum(), rows[0][0])
