# Random inputs, alternatives and checkers

Status: draft for 0.3.0. `std.rand` and the stress roles. Sources:
archived `design/spec/30-stress.md`, `plan/50-debugging.md`; decision
146 for laws. The tool that drives them is `tools/stress.md`.

## Randomness

- `Rng(seed)` is a deterministic splitmix64 stream, imported as any
  std name outside the prelude is: `use std.rand.{Rng}`.
  `rng.int(lo, hi)` (both ends inclusive), `rng.float()`, `rng.pick(xs)`,
  `rng.shuffle(mut xs)`, `rng.perm<D>()`. The permutation is a `[D]D`.
  There is no time-seeded `Rng`:
  programs that need randomness on the judge pass a seed they choose, so
  every run replays.
- Hashing salts (`HashMap`, string hashing) are fixed per build profile,
  not drawn from an `Rng`.

## Typed generators

`gen<T>(...)` generates any `Read` type within its contract, so the reads
are the input spec:

<!-- given: domain V = 0..5 -->
```cp
@gen fn input():
    let n = gen(1..=8)         // an Int
    let a = gen<[V]1..=1e9>()  // an array over a domain
    let s = gen<Str of "ab">(len: 1..=10)
    let g = gen<Graph<V, (to: V, w: 1..=9)>>(simple: true, connected: true)
    let t = gen<Rooted<V>>(shape: Random)  // a TreeShape: also Path, Star, Caterpillar, Binary
    let p = gen<Perm<V>>()
    print(n)
```

- `gen<Subset<B>>()` draws a uniform subset of up to 64 positions in constant time.
  Each draw, including one over an empty domain, consumes one `rand(Int.MIN, Int.MAX)`
  and keeps its low `B.count` bits. Drawing a mask never enumerates the subsets.
- `gen<Perm<V>>()` draws a uniformly random permutation through `Perm`'s own `Random` impl:
  `Perm<V>` is a struct over a `[V]V` (decision 702), so `gen<[V]V>()` still draws each element. `gen<Rooted<V>>(shape:)` takes a `TreeShape`, `Random`
  by default; its variants read bare there, as an expected enum's do (R02.7.1).
- `gen<Str>(len: 1..=10, of: "abc")` draws a length from `len`, then each character uniformly
  from `of` (`a` to `z` by default). `gen<Str of "ab">(len:)` passes its alphabet as `of:`, so
  the string it draws already holds to its type.
- `gen` is ordinary std (decision 702): `gen<T>(..)`, and a `gen()` that takes `T` from where
  its value goes, call `std.rand.Random`'s static `gen`; `gen(x)` calls `std.rand.Gen`'s
  `x.gen()`. No compiler table names it.
- `gen(r)` for a range `lo..hi`, `lo..=hi` or a stepped one draws a position uniformly as
  `r.nth(rand(0, r.len - 1))`, so `gen(lo..=hi)` is `rand(lo, hi)`, the same draw on the same
  stream.
- `gen<V>()` for a domain `V` draws a position uniformly, in \(O(1)\) as
  `V.nth(rand(0, V.count - 1))`, through the `Random` row every declared domain gets; a type's
  own impl beats it (R08.1.9). `gen<[V]E>()` draws each element in `V`'s order. A struct,
  record or tuple type with no `Random` impl of its own, such as `gen<(V, 0..3)>()` or
  `gen<(to: V, w: 1..=9)>()`, draws each field by its type's `gen()` in declaration order:
  `Random` is `@derive` (R08.1.6), so a field whose type has no `Random` leaves the struct
  without one, and E0606 names that field. An enum gets no derived `Random`; one without
  payloads is drawn as a domain (decision 709).
- `gen<T>(args)` for any other named type is `T.gen(args)`: a type is drawn by its
  `std.rand.Random` impl, a user type like a std one, and its `gen` may take named
  options (`fn gen(far: Bool = false) -> Pt`). A type without one has no `gen` to call.
- Constraints types cannot state go in `@gen fn input()`, which prints
  the input exactly as the judge would, using `gen` calls.
- Every `gen` choice is recorded, so the shrinker minimizes any failing
  case without a per-problem shrinker: it shortens collections, lowers
  numbers toward their range's low end, and removes edges, keeping only
  inputs that still satisfy every read contract.
- Sizes come from `with stress(max_size: ..., time: ...)` or the caps on
  an `@alt`.

## Alternatives

<!-- given: fn count(xs: List<Int>) -> Int = xs.len -->
```cp
@alt(count, n: ..=8)
fn count_slow(xs: List<Int>) -> Int: todo
@alt(program, n: ..=10)  // a whole-program brute
fn brute(): todo
```

- `@alt(f, caps)` marks another implementation of `f`; stress compares
  them on generated inputs. Inside the alt, a cap refines the capped
  value's type (`n: 1..=8`).
- An alt of a nested function is substituted at the real call sites
  during whole-program stress, so its preconditions hold; stressing it
  alone needs its own `@gen`.
- Alts are stripped from submissions.

## Checkers

- A relation `check: (input, ours, theirs) => Bool` on an `@alt`;
  equality is the default.
- A unary `@check fn ok() -> Bool` runs on every implementation's
  output, for problems with many valid answers. Inside it `read()` reads
  the test's input and `read_output()` reads the output being checked,
  token by token like `read`, with the same typed forms (`read_output<T>()`,
  `let x: T = read_output()`); it rejects by returning `false` or by a
  failing `assert`. `cpl test` and `cpl judge d input output` use it in
  place of an exact compare (decision 375). Under `@!multitest` it is shared code above
  the divider and runs once per test, on that test's input and output. Pair it
  with a brute that compares feasibility, since a unary checker cannot
  catch a wrong "impossible".
- A checker sees only the input and the output, never the solution's bindings: a fact
  it trusts (`let m = n - k + 1`) is restated from `input`, so a wrong
  derivation in the solution cannot pass its own check (decision 374).
- Floats compare with `close(a, b, abs:, rel:)`.

## Interactors

`@interactor fn judge(mut sol: Interactor)` is the other end of the pipes
for an interactive problem. Its `read()` reads the hidden test,
`sol.send(x)` prints to the program and `sol.recv()` reads the program's
next token at the expected type; a failing `assert` rejects the run.
Under `@!multitest` the hidden test starts with the test count, which the
harness, not the interactor, reads and sends the program (R10.4); the
interactor then runs once per test and reads that test only. `cpl run` runs both sides with
its input as the hidden test, and `cpl stress` generates the hidden test
from the interactor's reads. The program side is ordinary I/O with
`Wire()` (R10.4) (decision 375).

`Interactor` is ordinary std code, the `@role(interactor)` struct of
`std/show.cp`: `send` writes one line as `print` does, and `recv` swaps
the run's input for the solution's output, reads one value, and swaps
back. The fn takes no parameters or one `mut Interactor`, and returns
`()`, else E0328 (R06.4.3). Its build runs the file's `const` and `impl`
lines, not the solution's `let`, `var` and `domain` lines, then calls it.
Built as C++, the judge reads the hidden test from the file its first
argument names and talks to the solution on stdin and stdout, so the
interpreter, the engine and the C++ judge alike (decision 727). cpl-driver
does not build a judge under `@!multitest` yet and refuses it.

## Laws

`laws_hold(op, samples)` checks a value's declared laws; stress samples
laws of every operation value the program builds (`lib/ops-ranges.md`).
