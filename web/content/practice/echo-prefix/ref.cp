let s: Str = read()
let k: Int = read()
let z = z_function(s)
var echoes = 0
for i in 1..s.len:
    if z[i] >= k: echoes += 1
print(echoes)
