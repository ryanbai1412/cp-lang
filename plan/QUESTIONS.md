# Decision queue

Calls only Ryan makes: ones that change the language's character, and the design reviews for segment C. Everything else is an ordinary decision the owner makes and logs in `decisions.md`.

One entry per call, newest at the bottom of "Open":

```
### <domain>: <question>
Options, each with real code from a port or spec case.
Recommendation and why.
How to reverse it.
Meanwhile: the reversible default the lane works with.
```

Lanes never block on an entry: they work on the default and on everything else. When Ryan answers, the entry moves to "Answered" with the answer, and the decision goes into `decisions.md`.

## Open

### site: should the landing show 0.3 programs the compiler cannot run yet?
Options: (a) keep them as tabs with a "0.3 spec" badge and no Run, as today; the syntax and library tabs show no Run button; 4 of their 8 programs now run with a sample input (`web/content/landing/syntax/records.cp`), 4 are still `spec` (`web/content/landing/library/ioi05p2.spec.cp`); (b) show only programs that run, adding the rest as the compiler catches up; (c) lead each tab group with runnable programs, spec ones after.
Recommendation: (c). The first thing a visitor clicks should run; the 0.3 shape still shows, labelled.
How to reverse it: tab order lives in `web/lib/landing.ts`; one edit.
Meanwhile: (c).

### site: should guide code blocks become live runners?
Options: (a) static highlighted blocks, as today (`web/content/docs/guides/tour.mdx`); (b) every block with status `runs` gets a compact Run and "Open in playground"; (c) only on Learn pages.
Recommendation: (b). The gate already proves which blocks run; Run turns reading into checking, which is the docs-only bar.
How to reverse it: one MDX component mapping in `web/components/`.
Meanwhile: (b), built: `GatedCode` wraps each fence the gate measured `runs` in `LiveCode`, with Run when it prints on the supplied input.

### site: Learn for v0.3, breadth or depth?
Options: (a) 8 short chapters + 15 original judged problems covering a Div 2 A-C (today 3 chapters, 7 problems in `web/content/learn/read/`, `web/content/practice/`); (b) a full course to Div 1 topics; (c) freeze Learn and put the effort into guides and reference.
Recommendation: (a). It covers what a first contest needs and stays small enough to keep compiler-checked as the language moves.
How to reverse it: content only; chapters add or drop independently.
Meanwhile: (a).

### compiler: how does a product position lower?
`domain P = (R, C)`; `for (r, c) in P: if let q = P.at((Int(r) - 1, Int(c))): n += 1` (`spec/conformance/core-04/prod-at-neighbour.cp`).
Options: (a) in the IR a position of `P` is a tuple of factor positions `(R, C)`; `nth`, array offsets and `[P]T` indexing compute the row-major offset at the use. (b) a position is one packed row-major `Int`; factors are `div`/`mod` at the use.
Recommendation: (a). Neighbour steps and `(r, c)` destructuring are the common uses and stay free; storage is two small ints, narrowed by their ranges; it matches the C++ a contestant writes. (b) only wins on storage.
How to reverse it: the representation is one function in `crates/cpl-ir/src/lower/` plus the back ends' reading of it; switch there, rerun `cpl-conform all`.
Meanwhile: (a), which `devin/wip-product-domain` implements.

### compiler: one interpreter engine, no reference tree-walker?
Today `crates/cpl-interp/src/vm.rs` falls back to the tree-walker in `crates/cpl-interp/src/lib.rs` for anything it doesn't lower (13 of 13 runnable corpus programs fall back; `CPL_VM_STATS=json`), and wasm runs only the tree-walker.
Options: (a) lower everything into the VM, delete the tree-walker, run the VM on wasm; the C++ diff (`cpl-conform diff`) is the second opinion. (b) keep the tree-walker as a slow reference oracle.
Recommendation: (a). Every semantic change is otherwise written three times (walker, VM, C++), and the playground runs different code from `cpl run`.
How to reverse it: the tree-walker is in git history; restore it behind a flag.
Meanwhile: keep both until the fallback count is 0 on corpus and conformance, then delete.

### idioms: are the principles and idiom catalog Ryan's normative taste?
Options: (a) `spec/idioms/principles.md` + `lints.md`, changes go through this queue, lint rules must cite a practice (e.g. practice 5 "absence is an optional": `print(best ?? -1)` over `-1` sentinels); (b) docs only (`docs/`), lint-fmt free to diverge.
Recommendation: (a); lint and the skill need one source of "idiomatic", and it is Ryan's taste.
How to reverse it: move the files to `docs/`, drop the cite rule.
Meanwhile: land them under `spec/idioms/` marked non-normative; lint cites them.

### stdlib: Q1 what earns a prelude name
Today 192 names are in every program (`std/prelude.cp`). Decision 150 (core R11.3.2) already dropped the 80-name budget: a name is in exactly when a `lib/` chapter's main tables list it, and the cost is a collision, not a count; the deleted `check.sh` warned above 80 and nothing warns now. Usage (`python3 plan/domains/stdlib/measure.py prelude-usage`, table in `plan/domains/stdlib/prelude-usage.md`): of 305 reviewed ports and 100 hill-climb solutions, 5 names are used by at least 5% (`Mod`, `sum`, `Graph`, `Rooted`, `Comb`), 115 by at least one, 77 by none. The ports are v0.2 `port.cp` files, so they undercount v0.3-only names.
- (a) Keep decision 150: membership by the chapter tables; retire the 80 warning; use the usage table to review what a chapter's main table lists.
- (b) Decision 150 plus a usage floor: a table name used by no port or hill-climb solution needs a `use` (77 names today).
- (c) Restore a fixed budget of 80 (decision 94), cut by judgment.
Recommendation: (a). A rule a contestant can guess from the docs beats a usage cut that moves with the corpus; 5% would leave 5 names, which says usage alone is the wrong test. `cpl fix` (lint L0208) adds the `use` for any name that later leaves.
How to reverse it: a name moved out goes back with one line in `std/prelude.cp`.
Meanwhile: keep 192; nothing removed until answered.

### stdlib: Q2 an int range where a type argument names a domain
174 doc examples fail with E0204 "takes a domain by name, and `0..3` is a range", e.g. `std/dsu.cp`: `let d = Dsu<0..3>(); d.components == 3`, `std/beats.cp`: `BeatsSegTree<0..3>(fill: 2).all_sum == 6`.
- (a) Accept the range as an anonymous domain argument (like decision 159's inline `(V, V)` domain). One-liners stay one line.
- (b) Require a declared domain: `domain D = 0..3` then `Dsu<D>()`; rewrite the 174 examples.
Recommendation: (a). It is how the examples and ports are written, and a named domain still works where the index space matters.
How to reverse it: make E0204 fire again; `cpl fix` can name the domain.
Meanwhile: examples stay as written and count as blocked; a compiler request is filed only after the answer.

### stdlib: Q3 where the compiler/std line is
`crates/cpl-ir/src/lower/call.rs` string-matches 89 builtin names (`ir_builtin_names`, the count agreed with tech-debt); 40 are public std names (`plan/domains/stdlib/measure.py privilege`), e.g. `sort`, `sorted`, `first`, `sum`, `prefix`. Same call as tech-debt Q1 (the builtin floor). A user library can't do what these do.
- (a) Intrinsics only for storage, I/O, bit operations and numeric primitives; everything else (`sort`, `min`, `sum`, `first`, ...) is a std body, moved only once its C++ matches the builtin (perf gate).
- (b) Keep a small blessed core vocabulary in the compiler, listed and frozen.
Recommendation: (a), the "no privileged stdlib" rule in AGENTS.md; the perf gate keeps it zero-cost.
How to reverse it: a moved name goes back into the builtin table; its std body stays as the reference.
Meanwhile: move nothing; std bodies become the reference the builtins are tested against, and the list is classified with tech-debt.

### stdlib: Q4 one `split` for strings and sequences
Answered 2026-11-23 by (a): decision 456, associated types chosen by impl.

### stdlib: Q5 decision 419's real searches need one name over two return types
Answered 2026-11-23 by (a): decision 456, associated types chosen by impl.

### idioms: the re-port bar for the 305 tracked ports
Options: (a) rethink each from `dream.cp` to the EXEMPLARS bar (slow, defines idiomatic); (b) migrate `port.cp` mechanically to v0.3 (fast, gives judge proof and the lint FP corpus, keeps C++ shape).
Recommendation: (b) first for all 305, then (a) in review-score order; only (a) counts toward the taste and token targets.
How to reverse it: stop migrating and go straight to (a); migrated ports stay as baselines.
Meanwhile: (b) then (a).

### idioms: what gates the skill
Options: (a) the 20 dry-run problems (known to skill writers, can overfit); (b) a fresh unseen 20 each release, written to the dry-run shape.
Recommendation: (b) as the gate, (a) as a regression check.
How to reverse it: gate on (a) only.
Meanwhile: report both; gate on (a) until the first fresh set exists.


### tech-debt: which names may the compiler know (the builtin floor)?
Answered 2026-11-22 by the recommendation (Ryan's reversible-calls rule): decision 266, floor = storage, I/O, bits, numeric primitives.

### tech-debt: may the steward land pure-move refactors in other lanes' crates?
Answered 2026-11-22 by the recommendation: decision 267, yes, behaviour-free moves with a note in the owner's worklog.

### tech-debt: how strict are the debt ratchets?
Answered 2026-11-22 by the recommendation: decision 268, hard-fail; a named `--update` plus a decision raises one.

### stdlib: Q6 folds of an identity-less op are `?T` only through the op's type (needs compiler)
Answered 2026-11-23 by (a): decision 456, associated types chosen by impl.

### site: charge a generic instance to the crate that instantiates it?
`web/scripts/wasm-crates.mjs` charges a std or cpl generic to the first cpl crate in its name (`crateOf`), so `cpl_diag::sort_by_key<_, cpl_lint::library::find::{closure}>` counts against cpl_diag's budget. Only cpl_lint can name that closure, so the land gate's normalized functions already use `gateCrateOf` (the last closure's crate). Two attributions for one build is debt.
Options: (a) keep both: budgets by `crateOf`, gate by `gateCrateOf`; (b) budgets by `gateCrateOf`, each budget re-split once. Moved on a named build of d14bc834a (1,564 fns change crate), gz, budgets unchanged: cpl_syntax 157,808 -> 126,691 (-31,117), cpl_diag 44,120 -> 21,731 (-22,389), cpl_json -2,589, cpl_config -673, cpl_check +12,381, cpl_ir +11,458, cpl_lint +10,917, cpl_lsp +9,047 (76,209 vs 68,300), cpl_interp +5,891, cpl_wasm +1,316 (8,538 vs 7,400), cpl_fmt +192, cpl_judge +157.
Recommendation: (b). The crate whose change grows the code is the one charged, the gate and budgets agree, and `gateCrateOf` replaces `crateOf`. Budgets move with the bytes, so no crate gets room it didn't have.
How to reverse it: `crateOf` is one function; the budgets file is regenerated from a named build.
Meanwhile: (a). Owner to decide: Core (budgets) with site (measurement).

### idioms: does an integer literal take the `Mod` type of its sibling?
`type Z = Mod<998244353>; print(if c == 0: Z(2) else: 0)` is E0302 "expected `Int`, found `Mod<998244353>`"; so is `[(h, z)] + [(y, 1)]` with `z: Z`. R02.10.1 unifies `if`/`else` branches and list elements before generics are fixed, with only `None` joining `T` to `?T` named; R01.8.8 lets a list literal build any `ListLiteral` type, but no rule says whether an integer literal adopts a sibling's `Mod<P>` (spec/core/03-numbers-layout.md §5, R03.5.1, is silent). Ports: cf2022e1, cf2150b, cf2039f1.
Options: (a) a literal adopts the sibling's numeric type when it converts (`Z(0)`), as `let z: Z = 0` would; (b) no: write `Z(0)`.
Recommendation: (a). The branch's other side states the type, and writing `Z(0)` in an `else:` is ceremony.
How to reverse it: one unification rule in R02.10.1.
Meanwhile: the three ports stay owed in tests/corpus.tsv.

### idioms: does `[domain S]Char = read()` name `S`?
Decisions 1.6 and 2.14 keep opt-in `[domain S]Char = read()` for multi-string domain DP, but spec/ never shows the form; 2.14 says binding a package opens it as `[x.Idx]T` and spec/core/04b-keys.md uses only `t.Idx`. Ports reading `S.count` or `S.len` after `let s: [domain S]Char = read()` fail with E0201 "no `S` in scope": cheerio1s5, noimps22p5, ioi99p2, mccc5j4, nccc8s2.
Options: (a) the binding names `S` in scope after it (the decisions' spelling); (b) only `s.Idx` names it, and the form is `let s: [domain]Char = read()`.
Recommendation: (a) if 1.6 stands; then spec/core/04b-keys.md gains the form and a case.
How to reverse it: the ports switch to `s.Idx`.
Meanwhile: 4936224d3 rewrote the five ports with `let (domain I, b) = xs.with_domain()` (R04b.4.4), so none is owed; the decisions' spelling stays unshown in spec/.

### idioms: does an assignment's target type a `None` or a generic argument?
`(digit[x], used[d]) = (None, false)` with `digit: [X]?Digit` is E0806 "nothing here says what `None` is an optional of"; so is `(bowl[x], bowl[red]) = (bowl[red], None)`. `List(chain(top, snake, [(r, 0) for r in rows]))` with three lists of `(Int, Int)` is E0806 "nothing here says what `T` is in this call of `chain`". R02.10.1 makes inference local and joins `None` with `T` among siblings, but says nothing of a tuple assignment's places typing its right side, nor of a variadic `..seqs` fixing `T`. Ports: ccc99s5, wac6p6, yac7p2.
Options: (a) the places of a tuple assignment type the tuple, as an annotation would, and `chain`'s `T` comes from its arguments; (b) write the types.
Recommendation: (a). The types are on the same line.
How to reverse it: one inference rule.
Meanwhile: the three ports stay owed.

### idioms: does a function value whose parameter is wider fit a narrower slot?
`fn top_power(p: Int) -> Int` passed as `primes.map(top_power)` over `List<0..=2e9>` is E0302 "this function does not fit `(0..=2000000000) -> Int`"; `given.sorted(by: length)` with `fn length(s: (l: Int, r: Int)) -> Int` over `(l: 0..=1e9, r: 0..=1e9)` cells fails the same way. R04.4 item 2 makes a range value widen to `Int` free, and decision 246 forbids widening an array's cells, but no rule says whether a fn taking `Int` is a fn taking `0..=2e9` (each call widens one value, no copy). Ports: cf2237g, noi16p4.
Options: (a) a fn value fits where its parameters are wider (each call converts one value free); (b) no: write `p => top_power(p)`.
Recommendation: (a). The lambda wrapper is pure ceremony and costs nothing to remove.
How to reverse it: one subsumption rule.
Meanwhile: the two ports stay owed.

### idioms: does `if let` bind a value that is not optional?
`let at = a.inverse(); for v in Val: if let p = at[v]: ...` with `at: [Val]Pos` is E0501 "`if let` on a `Pos`" (the compiler's unbuilt list, which says the program is fine). R01.7.1 says "a binder's pattern is against the optional's value", so it names only optionals; whether a plain value always matches (like `let`) or is an error is not written. Ports: cf2084e, nccc10s4.
Options: (a) an error with a fix dropping the `if let` (the binder can't fail); (b) always matches.
Recommendation: (a). An `if` that can't fail misleads the reader.
How to reverse it: one line in R01.7.1.
Meanwhile: the two ports stay owed; no conformance case until this is decided.

### compiler: is a type nothing observes, as `len([])`'s item, silent?
`let n = len([])` checks today: the list's item type is a variable nothing fixes, and `len` reads none of it. check.md 4.2 settles such a variable at the body's `close` as `Error(Unobserved(origin))`, silently, and keeps E0806 for a local, parameter, result or result-only type argument nothing fixes (`let x = read()`). R01.3.4 says nothing of a type no value or call ever reads. Case: `crates/cpl-cases-bin/tests/check/close/len-of-empty-list.cp`.
Options: (a) silent: no value of the type exists, so nothing can go wrong with it; (b) E0806 "nothing here says what this list holds", as for `let xs = []`.
Recommendation: (a). The program has one meaning whatever the item type is; asking for an annotation that changes nothing is ceremony.
How to reverse it: one branch of `close` (`crates/cpl-check/src/close.rs`).
Meanwhile: (a).

### stdlib: does a domain of pairs build its index like a domain of ints does?
From polish pass 1 (`domain-pair-call`): `domain A = (1..=n, 1..=m)` then `A(1, 1)` is rejected with "`Range<(A.0, A.1)>` cannot be called", while `V(1)` builds an index of a one-axis domain.
Options: (a) `A(i, j)` builds the pair index, as `V(i)` does for one axis; (b) keep it rejected and say how to write the index (`(A.0(1), A.1(1))`) in the error.
Recommendation: (a). The obvious way is the one-axis one; a second axis should not change how an index is written.
How to reverse it: the domain call in check; one case.
Meanwhile: (b), a better error.

### stdlib: does `count` take a value as well as a predicate?
From polish pass 1 (`count-by-value-or-predicate`): `xs.count(true)` fails with "expected `(Bool) -> Bool`, found `Bool`"; `xs.count(x => x > 5)` works.
Options: (a) a second form `count(value)` that counts equal items, as Python's `list.count(x)`; (b) predicates only, and the error says `xs.count(x => x == true)`; (c) (b) plus operator sections (`count(> 5)`), a language change.
Recommendation: (a). C++ `std::count` and Python `count` both take a value; one form per meaning keeps both readable.
How to reverse it: one std overload and its cases.
Meanwhile: (b).

### stdlib: what does `topo` give on a cycle?
From polish pass 1 (`topo-coalesce`): `topo(g) ?? -1` is rejected (the fallback must be `List<V>`); `?? [-1]` too, since `-1` is no `V`. Ryan expected a sentinel.
Options: (a) keep `?List<V>`; callers write `if let order = topo(g): ... else: print(-1)`, and topo's doc page shows it; (b) a `topo_or(g, fallback)`.
Recommendation: (a). The type says a cycle has no order; the example teaches it.
How to reverse it: std/graph only.
Meanwhile: (a), with the example on topo's page.

### diagnostics: does consuming an optional argument discard propagation?
`let a: ?Int = None` followed by `debug(a?.abs)` gives E0804. R02.4.7 lists a call argument as an extent, but `dropped_question` looks inside calls in a discarded statement. (a) `debug` receives the optional argument; (b) the entire statement propagates, so require a fallback even here.
Recommendation: (a), because inspecting `None` should not require replacing it with `0`. Check ordinary calls and indexing too, rather than special-casing `debug`.
How to reverse it: clarify the extent rule and change the dropped-expression cases together.
Meanwhile: keep (b) visible in the `optional-drop/debug` snapshot. The control consumes the optional; it is not an equivalent rewrite.
