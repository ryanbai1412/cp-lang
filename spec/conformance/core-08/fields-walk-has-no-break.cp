// expect: E0501
// rule: 08.2.12
// engines: next
// An unrolled walk has no loop to leave, so `break` in it is refused.
for f in fields((1, 2)):
    if f == 1: break  // <- here
    print(f)
