// expect: ok, output "YES NO NO"
// engines: next
domain P = 0..2
print(yes((P, P).row_starts(2)), yes((P, P).row_starts(1)), yes((P, P).row_starts(0)))
