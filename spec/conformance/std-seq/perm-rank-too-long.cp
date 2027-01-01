// expect: R0401
// The rank of the identity fits, but 21! does not.
print([i for i in 0..21].perm_rank()) // <- here
