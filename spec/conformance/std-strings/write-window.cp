// expect: ok, output "bcdefcd[def]"
let s = "abcdefg"
let middle = s.window(1, 6)
middle.write_out()
middle.window(1, 3).write_out()
s.window(4, 4).write_out()
var text = "["
text.append(s.window(1, 6).window(2, 5))
text.append("]")
print(text)
