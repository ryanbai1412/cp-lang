// expect: E0611
// rule: 05.11.2
// tool: run
// file: cp.toml "[libs]\nkit = \"kit\"\n"
// file: kit/m.cp "var total = 0 // <- here\npub fn g() -> Int = 1\n"
// A top-level `var` is allowed only in the program's main file, so a library fn reads only its
// arguments, captures and top-level `let`s.
use kit.m.{g}
print(g())
