// Source: Universal Cup 4 Stage 25 (Zagreb) H (Median Single-Character Deletion)
// Problem: for a string s (2 <= |s| <= 1e6, sum of |s| <= 1e6), sort the |s| strings
//   made by deleting one character, by text then position, and print the position of
//   the median one (index n / 2).
// Solution: deleting i and a later j agree up to i, then differ at the first character
//   after i that is not s[i]: i ranks after every later deletion when that character is
//   larger, else before. A right-to-left scan pushes i to `right` or `left`, so
//   `left.rev + right` is the order, O(n).
// limits: 1000 ms, 1024 MB
//
// Given `s` (`2 <= |s| <= 1e6`, sum of `|s|` at most 1e6), compare deleting position `i` vs any
// later position `j > i`: both strings agree before `i`, then compare `s[i + 1]`
// against `s[i]` (skipping equal runs to the first `s[k] != s[i]`).
// Scanning `i` right-to-left, `go_right` records whether the next distinct
// character after `i` is strictly larger (`s[k] > s[i]`):
// - If `go_right` is true (deleting `i` raises the first differing char), `i`
//   ranks after all later deletions (`right.push(i)`).
// - If `go_right` is false (deleting `i` lowers the first differing char), `i`
//   ranks before all later deletions (`left.push(i)`).
// Thus `left.rev + right` is the exact lexicographical order of all `n`
// deletions, and index `n / 2` is the median.

@!multitest
let s: Str = read()
let n = s.len
var left: List<Int> = []
var right: List<Int> = []
var go_right = false
for i in (0..n).rev:
    if go_right: right.push(i)
    else: left.push(i)
    if i > 0 and s[i] != s[i - 1]: go_right = s[i - 1] > s[i]
let del = (List(left.rev) + right)[n / 2]
print(Str(s[0..del]) + Str(s[del + 1..n]))
