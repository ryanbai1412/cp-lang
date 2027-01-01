// expect: ok, output "5"
// rule: 01.7.6
var sum = 0
for i in 0..6:
    let x = match i:
        1 => continue
        4 => break
        _ => i
    sum += x
print(sum)
