# Syntax at the edges: program shape, I/O, stress, contexts, checks, lints

Non-normative design-space map (2026-11-30), to finalize the syntax of
everything that is not the algorithm itself. For each area: what the spec
says today, prior art, the axes, and a recommendation. Spec chapters:
`spec/core/09-contexts-checks.md`, `spec/core/10-io.md`,
`spec/lib/random-stress.md`, `spec/tools/stress.md`, `spec/tools/cp-toml.md`.

## The picture: one ladder of scopes

Every setting in this doc (I/O format, checks, lints, stress sizes, judge
limits) is a value attached at some scope. The question per area is just
which rungs it may use, and which spelling each rung has.

```text
scope        today's spelling                         used for
-----------  ---------------------------------------  ----------------------------
project      cp.toml [lints] [judge] [limits]          lint levels, judge profile
file header  // limits:  // judge:  // input/output:   limits, profile, examples
             @!multitest                               program shape
             with io(base: 1)   (bare, top of file)    io, checks, lint, stress
item         @with(...)* @memo  @alt  @test ...        roles, per-fn settings
block        with checks(overflow: off):   unchecked:  hot loops, escapes
rest-of-blk  with lint(x: allow)   (bare line)         same, no indent
statement    with lint(x: allow): stmt   (one line)    one-off suppression
expression   read(base: 0)  print(.., sep: ",")        call argument beats all
```

`*` named in R01.3's word table, not yet specified in chapter 9.

Three spellings share the file-header rung (magic comments, `@!` directive,
bare `with`). That is the main incoherence this doc finds.

## 1. Program shape

Today (decision 20, R10.1): the file is its statements, no `main`.
`@!multitest` is a divider, not a wrapper: above runs once, below runs per
case in a fresh scope. `@!multitest(until_eof)`. Top-level `return` ends
the case. IOI tasks: `@grader fn`, `extern fn`.

```cp
let sv = Sieve(2e6)
@!multitest
let n: 2..=2e6 = read()
print(yes(sv.is_prime(n)))
```

Prior art: C++ `int t; cin >> t; while (t--) solve();` (re-indent, globals
leak between cases); Python scripts (flat, same as ours); Kotlin Heroes
templates (`repeat(readInt()) { ... }`); Go/Rust `fn main`; GCJ-style
`Case #i:` output; UVa/POJ "until EOF" and sentinel (`0 0`) termination.

Axes: wrapper vs divider; how the case count arrives (count first, EOF,
sentinel, none); case-indexed output; shared vs per-case state.

Gaps found:

- `Case #k:` output has no mechanism; the lint catalogue already names a
  fix `multitest(prefix:)` that the spec does not define
  (`spec/idioms/lints.md` case_prefix_by_hand).
- Sentinel-terminated input (`0 0` ends) has no multitest form; it is
  `read_all(until:)` or a loop.
- Corpus drift: 262 `@multitest` (no bang), `@multitest(count: ..)`,
  `@multitest(sum: n <= 2e5)` still in corpus/tests; the `sum:` one is a real
  idea (the cross-case bound "sum of n over tests <= 2e5") with no home.

Recommendation: keep the divider. Fill it out as one directive with named
options, the same shape as a context call:

```text
@!multitest                         count first (default)
@!multitest(until_eof)              no count
@!multitest(until: (0, 0))          sentinel case, consumed, not run
@!multitest(prefix: "Case #{t}: ")  t is the 1-based case number
@!multitest(sum: n <= 2e5)          cross-case bound: checked build + stress sizes
```

`t` (the case number) as a name visible below the divider is the open
question; `prefix:` alone covers ~all uses.

## 2. Reading and printing

Today: type-directed `read<T>()` / `let x: T = read()`; ranges validate;
`[n]T`, records, grids, enums by tag; `read_all`, `read<?T>()`; `print`
joins by `io.sep`; `Bool` and `?T` don't print (`yes(b)`, `?? d`);
interpolation `"{x:.9}"`; `Wire` for interaction. Mostly settled.

Prior art: scanf formats; Python `map(int, input().split())`; Rust
`proconio`'s `input! { n: usize, a: [i64; n] }` (closest relative: a
declaration-shaped read of many names at once); Kotlin `readInts()`;
testlib's `inf.readInt(1, n, "n")` (validating reads, same as our ranges).

Axis left: how many names one read statement binds. Today it is a tuple:

```text
let (n, k): (1..=2e5, 1..=n) = read()
let a = read<[n]Int>()
```

Option (proconio-style statement, not in the spec):

```text
read n: 1..=2e5, k: 1..=n
read a: [n]Int
```

Recommendation: don't add it yet. The tuple form is one rule, and the
type-directed read already removes most of proconio's win. Revisit if the
blind evals show the tuple spelling as friction.

## 3. Stress, tests and examples

Today: in-file roles as decorators, stripped from the submission:
`@test fn`, `@alt(f, n: ..=8)`, `@alt(program)`, `@gen fn input()`,
`@check fn ok() -> Bool`, `@interactor fn`, `@laws(sample:)`; sizes from
`with stress(max_size:, time:)`; examples as `// input:` / `// output:`
comments; failing cases saved to `d.tests/stress-<seed>.in`; shrinking
replays recorded `gen` choices (Hypothesis's approach).

Prior art: CP tradition is three files (brute.cpp, gen.py, stress.sh) plus
testlib generators/checkers (Polygon); Rust `#[test]` and doc tests;
Python doctest; Zig `test "name" { }` blocks; Go `func TestX`; Hypothesis
`@given` with recorded-choice shrinking; QuickCheck/proptest.

Axes: same file vs separate files; decorator vs block (`test "name":`);
examples as comments vs code; where caps live; how roles are stripped.

Gaps and drift: corpus still has `@brute(main)` and `@stress(tree)` (std
graph uses `@stress(...)` as a generator-shape tag, a different meaning
from the `stress` context); examples are magic comments the parser can't
see, while everything else in this area is syntax.

Recommendation: keep decorators (one file is the point; a role is an
annotation on code that already exists, which a block would not express).
Keep `// input:` / `// output:` (pasting a sample must be zero friction;
doc tests set the precedent) but make them the *only* magic comments
(see section 6). Rename std's `@stress(tree)` tag so `stress` names one
thing.

## 4. Contexts (`with`)

What it is: a library declares a record of compile-time settings with
defaults; `with ctx(field: v)` sets it for a block (or, as a bare line,
for the rest of the block); a call argument beats every `with`.

```cp
pub context io:
    base: 0..=1 = 0
    sep: Str = " "
    answers: (Str, Str) = ("YES", "NO")
    precision: ?Int = None
```

Lexical, not dynamic: a fn sees the contexts where it is written; one that
should follow its caller says `uses io` (Scala 3's `using`). Values are
compile-time only (runtime values are fresh types, `type Z = Mod(p)`).
Std contexts: `io`, `checks`, `lint`, `stress`; user libraries add their
own. Corpus use: `io` 63, `checks` 32, `lint` 18.

Prior art: Python `with` (runtime resource manager: same word, different
meaning); Racket `parameterize` and Jai/Odin `context` (dynamic); Scala 3
`given`/`using` (lexical implicits); Koka effect handlers; Nim
`{.push checks: off.}` / `{.pop.}`; C# `checked { }` / `unchecked { }`;
Rust `#[allow]` / `#![allow]` attributes.

Axes: lexical vs dynamic; compile-time vs runtime; one mechanism vs a
syntax per feature; which scope rungs (picture above).

Critique:

- The mechanism is right: one precedence rule for every knob, and
  lexical + compile-time is what lets `- io.base` fold away.
- The word `with` will read as Python's resource manager to every
  contestant. Alternatives: `using io(base: 1)`, `set io(base: 1)`,
  `@io(base: 1)`. I'd still keep `with` (Kotlin, Pascal and Swift readers
  read it as "in the setting of"), but it is the call to make now.
- The bare rest-of-block line is novel and earns its place (no indent for
  a file-wide setting). Keep the formatter rule that it comes first.

## 5. Checks and `unchecked`

Today (decision 148): checked builds (`cpl run`, test, stress) trap on
bounds, ranges, overflow, unwrap, div, asserts, reads; release (judge) runs
none. Knobs:

```cp
with checks(overflow: on, bounds: on):  // keep in release too
    todo
with checks(overflow: off):             // drop in checked builds too
    todo
unchecked:                              // all off, every build
    todo
```

Plus judge-profile `release_checks: [ranges, overflow]`, and the unsafe
tier `@trusted:` / `@cpp`. Corpus use is concentrated: `overflow: off` 12,
`asserts: on` 11, everything else 1-2.

Prior art: C# `checked`/`unchecked` blocks (the direct ancestor); Zig
`@setRuntimeSafety(false)` per block; Swift `&+` per operator; Rust
`wrapping_add` per call and `unsafe { }` per block; Nim pragmas per
region; Ada `pragma Suppress(Overflow_Check)`; C++ `-DLOCAL`,
`-fsanitize`.

Axes: granularity (operator / call / block / fn / file / build); named
checks vs all-or-nothing; greppable escape vs general knob.

Critique: `unchecked:` is a second spelling of `with checks(all: off)`,
which is exactly the reason decision 243 removed `@allow`. It still earns
a keyword the way Rust's `unsafe` does: it marks a trust tier and is the
thing a reviewer greps for. Recommendation: keep it, and define it in the
spec as that sugar (an `all:` field on `checks` is new) (one meaning, two spellings, with the reason written
down). No per-operator form: `wrapping_*` methods already cover the one
real case (hashing).

## 6. Lint suppression

Today (decision 243): `with lint(name: allow)` is the only in-code
spelling (`@allow(name)` is E0503); levels allow/warn/deny in
`cp.toml [lints]`; lints are declared by the library that owns the names,
via `@lint(name, from:, to:, holes:)` in std.

Because `with` has a one-line form, one statement is already covered
(verified: `cpl lint` drops L0301 on this line):

```text
with lint(float_equality: allow): assert x == y
```

Prior art: comments (`# noqa: E501`, `// NOLINT(check)`,
`// eslint-disable-next-line rule`, `# type: ignore[code]`): line-level,
invisible to the parser; attributes (Rust `#[allow]`, Kotlin `@Suppress`):
item-level; Rust 1.81 `#[expect(lint, reason = "..")]`: warns when the
suppressed lint stops firing.

Recommendation: keep `with lint(...)` as the one spelling; add two things
from Rust's `expect`:

- level `expect`: `with lint(x: expect)` is a warning if `x` no longer
  fires there, so stale suppressions surface (the feedback loop);
- optional `why: "..."` on any `with lint`, shown by `cpl explain`.

No comment form: a suppression the parser can't see is the "secret under
the hood" the principles forbid.

Drift: the spec's own example says `float_eq`; the lint is
`float_equality`; one corpus file says `float_equals`.

## 7. File-level metadata (cross-cutting)

Today the file header mixes three spellings:

```text
// limits: 2s 256MB         magic comment (cpl-contest reads it)
// judge: codeforces        magic comment (cpl-judge reads it)
// input: "3\n1 2 3\n"      magic comment (examples)
@!multitest                 directive
with io(answers: ("Alice", "Bob"))   context
```

Options:

1. Status quo.
2. Settings are contexts, shape is a directive, examples are comments:
   `with judge(profile: codeforces, time: 2s, memory: 256mb)` replaces
   `// limits:` and `// judge:`; `// input:` / `// output:` stay.
3. Everything a directive: `@!limits(2s, 256mb)`, `@!judge(codeforces)`.

Recommendation: 2. Limits feed lints (memory) and stress (time), so they
are settings, and settings are contexts. Then the rule is: comments are
for humans and examples, `@!` is program shape, `with` is every knob.

## Decisions to make, in order

| # | Question | Recommendation |
|---|---|---|
| 1 | Keep the word `with`? | yes |
| 2 | Limits and judge as `with judge(...)` instead of magic comments? | yes |
| 3 | `@!multitest` options: `until:`, `prefix:`, `sum:`? | yes, all three |
| 4 | Define `unchecked:` as sugar for `with checks(all: off)` (new `all:` field)? | yes |
| 5 | Add lint level `expect` and `why:`? | yes |
| 6 | proconio-style multi-name `read` statement? | not now |
| 7 | Examples stay `// input:` / `// output:` comments? | yes |
