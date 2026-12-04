// expect: ok, output "6 1 5"
// engines: next
type Z = Mod<7>
print(Z(3) ** 3, Z(3) ** 0, Z(3) ** -1)
