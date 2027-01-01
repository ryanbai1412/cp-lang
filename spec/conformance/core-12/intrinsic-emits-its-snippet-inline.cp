// expect: ok
// rule: 12.14.3
// cpp: readable
// has: "cpl_popcount((uint64_t)(INT64_C(7)))"
// lacks: "// popcount"
// The C++ of a call of an `@intrinsic` fn is its entry's snippet, with no call of the fn.
print(popcount(7))
