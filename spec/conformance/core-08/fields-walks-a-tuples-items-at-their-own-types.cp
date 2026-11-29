// expect: ok, output "1\na\n7"
// rule: 08.2.12
// engines: next
// `fields` walks a tuple, once per item, each at its own type.
for f in fields((1, "a", 7)):
    print(f)
