// expect: E0203
// rule: 04.4.22
// A `List<Char>` is not a `Str` and does not call a `self: Str` fn, or `['R', 'W'].join("")` would join `""` with `"RW"` as the separator and print an empty line.
print(['R', 'W'].join("")) // <- here
