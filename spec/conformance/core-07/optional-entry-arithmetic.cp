// expect: ok, output "7 4 3 9\n-1 -1 -1\n3 2 2"
// rule: R07.9.9 R06.4.12 R02.4.4
// Read the value on either side of a lifted operator, keeping absence.
let xs = [3, 6]
let empty: List<Int> = []
print((xs.max() + 1) ?? -1, (10 - xs.max()) ?? -1, (xs.max() - xs.min()) ?? -1, (xs.max() + xs.min()!) ?? -1)
print((empty.max() + 1) ?? -1, (4 - empty.min()) ?? -1, (xs.max() - empty.min()) ?? -1)
print((9 / xs.min()) ?? -1, (2 & xs.max()) ?? -1, (8 % xs.min()) ?? -1)
