// expect: ok, output "5"
let x: ?Int = 5
for i in 0..1:
    var left = 1
    while let y = (if left > 0: x.clone() else: None):
        left -= 1
        print(y)
