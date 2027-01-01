let n: Int = read()
var a = List.filled(n, 1)
for i in 1..n:
    a[i] += a[i - 1]
print(a[n - 1])
