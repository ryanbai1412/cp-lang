// expect: R0401
// A list's integer payload can name a position beyond its keys.
print([0, 1, 65].perm_rank()) // <- here
