# 06. Backends and the event stream

Three sibling crates read instance IR. They share no code except through
`cpl-next-ir` (node kinds, `ops`, intrinsic table). Their agreement is a
test (`engine-agreement`), never shared logic.

## Common run interface

All types in `cpl-next-base` (plain data), so tools can name them via the API.

```rust
pub struct RunInput { stdin: Bytes, peer: Option<PeerSpec>, limits: Limits, seed: u64, entry_args: Vec<Value> }
pub enum Outcome {
    Finished { stdout: Bytes, exit: i32, used: Usage },
    Failed   { check: CheckKind, at: SourceId, message: String, values: Vec<Shown>, stdout_so_far: Bytes },
    Limit    { which: LimitKind, at: SourceId, estimated: bool },
    Stalled  { waiting_on: Side },                    // interactive deadlock
    CompilerBug { inst: InstKey, detail: String },    // a backend met IR it cannot run: never a user error
}
pub trait Sink { fn event(&mut self, at: EventAt, e: Event); fn wants(&self, c: EventClass) -> bool; }
```

A program is immutable and shareable across threads; a run owns all its
state. Nothing survives a run. Runs are deterministic for equal
`(program, RunInput)`; randomness comes only from `seed`.

## Reference interpreter (`cpl-next-interp`)

- Reads `Canonical` (not raw: the required rewrites define meaning such as
  check placement; running canonical keeps one meaning).
- Written for clarity: a tree walker over `Func<Concrete>`, values as
  `enum Value`, every intrinsic via `IntrinsicRow::model`.
- Used for: constants (`const_value`), the oracle in agreement tests, and
  the browser playground when the engine isn't built for wasm.
- Speed is not a goal; correctness is. Target: < 2,000 lines.

## Engine (`cpl-next-engine`)

- Reads `Optimized`. `compile(&Optimized) -> Code` (register bytecode with
  layouts from `Layouts`), `Code::run(&RunInput, &mut dyn Sink) -> Outcome`.
- The run path of `cpl run`, `cpl stress`, `cpl trace`. Target speed:
  within 5x of `-O2` C++ (M2).
- Peephole/superinstruction work stays inside the engine and may assume
  nothing the IR doesn't state.

## C++ emitter (`cpl-next-cpp`)

- `emit(&Optimized, &JudgeProfile) -> CppFile { text: String, size: usize, headers: Vec<&str> }`.
- Self-contained C++17, one file, byte-deterministic, functions in
  `InstKey` order, names derived from `ItemId` paths with a stable
  disambiguator.
- Reads only the IR, the intrinsic table's `cpp` snippets and the profile.
  Any per-judge difference (int widths, `__int128`, I/O speed-ups) is a
  field of `JudgeProfile`, never an `if` on the judge's name.
- `size > profile.size_limit` is an error the API reports before the user
  submits (J9).

## Events (contract 8, kept)

One stream feeds trace, debugger, coverage, profiling, `explain --run` and
stress shrinking.

```rust
pub enum Event {                       // Semantic: compared across backends
    Enter { inst: InstKey, args: Vec<Value> }, Exit { result: Value },
    Bind { local: SourceId, value: Value },
    Write { root: SourceId, path: Vec<Step>, op: WriteOp, value: Value },
    Branch { at: SourceId, taken: bool }, Output { bytes: Bytes },
    Input { token: Bytes, read_at: SourceId }, Fail { check: CheckKind, at: SourceId },
    // Mechanical: reported, never compared
    Alloc { bytes: u64 }, Free, Instruction,
}
pub struct EventAt { call: CallPath, site: SourceId, nth: u32 }
pub struct Recording { snapshot_hash: u64, input: RunInput, compiler: Version, events: Vec<(EventAt, Event)> }
```

- Event points are inserted by `opt::canonical` when `build.events` is
  on; backends emit exactly the `Stmt::Event`s present. A backend adds no
  semantic events of its own.
- With events off, no event code exists in the program (zero cost).
- Interp and engine produce identical semantic streams for every corpus
  case (`events-agree` suite).

## Showing values: one rule

```rust
pub fn show(v: &Value, ty: &CTy, layouts: &Layouts, budget: Budget) -> Shown;  // in cpl-next-ir
pub struct Shown { text: String, parts: Vec<(Label, Shown)>, elided: Option<u64> }
```

Used by `print`'s default format (via the `Show` role's std impl for
user-facing output), failure messages, hover of runtime values, the trace
viewer and the debugger. No other value formatter exists (check
`one-owner`).
