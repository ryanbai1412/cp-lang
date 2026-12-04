# Adversarial review: `plan/next` compiler and tooling architecture

Repo `ryanbai1412/cp-lang` @ `a3582345e` (main). Reviewer read the product docs (`handbook/principles.md`, `handbook/product/*`), the spec (`spec/README.md`, `spec/core/00`, `05`, `06`, `12`, `13`), then `plan/next/requirements.toml`, `architecture.md` and all 20 `design/*.md`, formed findings, and only then skimmed `research/summary.md` and `validation/spikes.md` to cross-check numbers. Nothing in the repo was edited.

**Labels.** *Verified* = I checked it in the docs/spec text or the code, or measured it. *Inferred* = my reasoning from the design, not shown by a test or measurement.

**Measurements (this VM, debug build, `target/debug/cpl-dev`):**

| What | Result |
|---|---|
| `cpl-driver /tmp/p1.cp --cpp \| wc -c` for `print(1)` | **39,666 bytes** (requirement `cpp.size`: ≤ 32 KB) |
| `cpl-driver --check print(1)` wall, debug | 7.7 s (the author measured 0.74–0.8 s on release; the budget is 150 ms) |
| `requirements.toml` entries with `check = ""` | **68 of 68** |
| Source lines (`src/**/*.rs`) | check 23,343 · decls 14,486 · syntax 12,984 · driver `cpl-dev` 10,492 · own 4,787 · engine 4,695 · ir 4,132 · link 3,596 · lower 2,008 · cpp 1,589 · interp 935 · opt 885 · db 785 · ops 615 · lsp 13,418 · lint 23,467 · stress 17,940 · cli 12,187 · wasm 1,195 |

Severity: **Critical** = migration built on this breaks correctness or the gate. **High** = a contradiction or loophole that lets the target drift or fail its own requirements. **Medium** = a real gap with a contained blast radius. **Low** = hygiene.

---

## Critical

### C1. The pipeline puts ownership and the interpreter at three different stages. *Verified*
**Docs:** `architecture.md` §The compiler pipeline and §Contracts; `design/ownership.md` §2 "Two halves, two places"; `design/ir.md` §2 Stages and §9; `design/backends.md` §1.
**Problem:** The core data flow is not settled, so no interface downstream of `check` is well defined.
- `architecture.md`: `own` reads typed bodies and runs between `check` and `lower` ("the only place ownership is decided").
- `ownership.md` §2: `own::check(item)` runs on **generic IR** (after `lower`), and `own::lower(instance)` runs on **instance IR after link**.
- `ir.md` §2 line 21: `canonical ─own::after─> owned`, and line 25: "Interpreter runs `owned`". But §9 line 102 adopts "raw (interpreter)", and `backends.md` §1 line 11 says the interpreter reads **raw IR**.

Raw IR has no explicit copies or drops. An interpreter on raw IR must decide moves, drops and lend ends itself. That is a second ownership implementation, which breaks the "one owner per fact" rule (`architecture.md` R9, guardrails §4) and makes `engine.agree` a test of two ownership engines rather than of codegen.
**Evidence:** the line references above (ir.md:21,25,102; backends.md:11; ownership.md:21–24).
**Fix:** Put one normative stage table in `architecture.md`, generated into each design. For each stage give: input IR, output IR, query key, may it reject?, and which backends read it. Pick one interpreter input. My recommendation is `owned` generic IR, so the interpreter checks the optimizer and the backends, not ownership. If an independent ownership oracle is wanted, make it a separate nightly differential, not the interpreter.

### C2. The signature firewall contradicts the spec twice: return types are inferred and `lends` is declared. *Verified*
**Docs:** `design/items.md` §4 (invariant: signatures never depend on bodies); `design/db.md` §3; `design/ownership.md` §8 (row "Summary derived from the body on demand … **adopt**"; "users write no lend clauses").
**Problem:**
1. The spec lets a non-recursive fn leave its return type out: `spec/core/06-control-functions.md:118`, "recursion leaves the return type open, annotate" (R06.2.3). So `signature(item)` depends on the body for every unannotated fn. The firewall that early cutoff and the keystroke budget (`editor.keystroke-latency`) rely on does not hold.
2. The spec says lending follows from the **signature, never from the body**: `spec/core/05-ownership.md:135` (R05.5.3). It also says "A fn returns an owned value, unless it is declared `lends`": `:241` (R5). `ownership.md` §8 adopts body-derived summaries and "users write no lend clauses". The design silently overrides the normative spec. AGENTS.md calls such a disagreement "a bug to resolve, not a rule to pick from".

Body-derived summaries also turn a body edit into a whole-SCC recheck of callers. That is the opposite of what the firewall promises.
**Evidence:** the spec lines quoted above; the ownership.md:99 row.
**Fix:** Split the query: `declared_signature(item)` (body-free) and `inferred_result(scc)` (body-dependent, cut off by value). Document that unannotated results put the item on the slow path, and count such items (counter O7). Follow the spec for lends: summaries come from the signature. If Ryan wants inferred lends, that is a spec change through the RFC process, not a design-doc adoption.

### C3. The migration plan deletes the only working gate and accepts a red main. *Verified*
**Docs:** `architecture.md` §Open questions for Ryan ("the old pipeline goes first … main may be red"); §What this keeps, changes and deletes.
**Problem:** The plan deletes about 230k lines of the old pipeline before the API, the tools and their tests are retargeted. But:
- the 1,471 tool tests are coupled to the old AST 291 times (research summary item 4);
- 570 non-pass rows are rejected in `check` (summary item 1);
- std has 190 diagnostics in 15 modules (item 3).

AGENTS.md says "Main stays green". `requirements.toml` has `eng.plan-executable` with `check = ""`. A red main with many agents means every agent's change is unverifiable, and the "status only improves" ratchet has no baseline.
**Evidence:** the architecture.md open question; the research summary numbers; AGENTS.md principles.
**Fix:** Before deletion, require that each tool's gate (completion recall, hover-everywhere, edit replay, fuzz) runs green against `cpl-api` on the new pipeline. Use a per-tool cut-over that keeps main green. State the exit criteria as `xtask exit <phase>` checks in `requirements.toml`.

### C4. Every requirement is unchecked, and the design's numbers drift from them. *Verified*
**Docs:** `requirements.toml` (whole file); `architecture.md` §Guardrails; `design/guardrails.md` G8.
**Problem:** All 68 requirements have `check = ""`. The design promises mechanical enforcement (G8, "every requirement has a passing check") but enforces nothing today. Because nothing binds the design docs to the numbers, they already disagree with the requirements (C5, H1–H4). `accept.friend-run`, the Milestone 1 acceptance itself, has `proof = "gap"`: the most important requirement is formally allowed to have no proof.
**Evidence:** `grep -c 'check = ""'` gives 68; there are 68 `[[req]]` entries; requirements.toml:437.
**Fix:** Before migration, every requirement gets a named check id, even a stub that fails. G8 must fail when a check is missing, not just when a check fails. `proof = "gap"` must not be allowed for any M1 requirement. Generate each design doc's budget table from `requirements.toml` (one source), so a doc cannot restate a number.

### C5. `cpp.size` fails on `print(1)`, and the design quietly loosens it. *Verified, measured*
**Docs:** `requirements.toml` `cpp.size` ("Every emitted solution is at most 32 KB"); `spec/core/13-lowering.md` R13.1.1; `design/ir.md` §5 (median ≤ 32 KB, max ≤ 64 KB); `design/backends.md` §4c (< 64 KB).
**Problem:** The requirement and the spec say every solution ≤ 32 KB. The designs restate it as a median, or as 64 KB. Meanwhile `print(1)` emits **39,666 bytes**, and 66% of that is fixed prelude (spikes S-cpp-size). The author measured the corpus at median 52.6 KB and max 218 KB. Restating a requirement in a design doc as a weaker number is exactly the degradation the guardrails claim to prevent.
**Evidence:** my measurement; requirements.toml:134; ir.md §5; backends.md §4c.
**Fix:** Keep 32 KB per judge profile (`JudgeProfile.size_kb`) as the hard gate. Design the emitter for it: emit runtime pieces on demand (tree-shake the prelude per used intrinsic), and outline duplicated monomorphic bodies. Add a blocking O7 counter: emitted bytes per corpus program, with max ≤ profile limit.

---

## High

### H1. Engine speed and replay-overhead numbers contradict each other. *Verified*
**Docs:** `requirements.toml` `engine.local-speed` (5× of -O2) and `debug.replay-overhead` (+20%); `design/backends.md` §2 and §4c (3× p95; "recording overhead ≤ 3×", line 57); `design/trace.md` §6 (+20%, < 16 bytes per event as JSON lines).
**Problem:** Three different targets, and the +20% one is not physically plausible as designed. `trace.md` records `Read`/`Write`/`Enter`/`Leave` events per operation into JSON lines averaging < 16 B. A JSON object with a place id and value ref is already larger than 16 B. Writing even 8 B per engine operation costs more than 20% of an interpreter-speed op.
**Evidence:** requirements.toml:94,334; backends.md:57,60,107; trace.md §6.
**Fix:** Change the mechanism, not the number. Record only nondeterminism (input bytes, limits, seed) plus periodic checkpoints. The engine is deterministic, so replay and reverse-step re-execute from the nearest checkpoint, and the overhead is checkpointing only. Generate one number for each requirement into backends and trace.

### H2. Release-mode checks contradict the spec and the requirement. *Verified*
**Docs:** `design/backends.md` §3 line 69 ("keep them unless proven") and §8 line 150 ("release keeps checks … adopt prior"); `requirements.toml` `build.debug-release-agree` ("release does not trap by default"); `spec/core/09` / `13` R13.1.4.
**Problem:** The design keeps checks in release builds. The requirement says release does not trap by default. Keeping checks also makes `cpp.speed` (p95 ≤ 1.1× hand-written C++) much harder in hot loops, which is the CP use case.
**Evidence:** backends.md:69,150; requirements.toml:150.
**Fix:** Decide through the spec. Either drop checks in release (matching the requirement) and make "debug = release on valid programs" the differential, or change the requirement. In either case judge profiles should say which checks they keep (`kept_checks`), so `cpl build` can explain it.

### H3. The WASM/playground dependency story is three-way inconsistent. *Verified*
**Docs:** `design/web.md` §1, §4 inv 1 and §8 ("depends only on `cpl-api`", "wasm size is the api's size", bundling stress/lint/lsp rejected); `architecture.md` §Contracts (wasm uses api, lsp, fmt, stress); `design/lsp.md` (stress/trace through spawning `cpl --json`; wasm reuses the LSP crate); `requirements.toml` `site.playground` (check, run, trace, stress in the browser).
**Problem:** The playground needs stress and trace. Those are tool crates, not API. A browser cannot spawn processes, so the LSP's spawn path does not work in wasm. Either wasm links the stress and trace crates (and the size claim and "api only" rule are false), or the playground drops required features. The `site.wasm-size` budget (~1.8 MB gzip) has never been measured ("not measured this session", research/site.md:21).
**Evidence:** the quoted lines.
**Fix:** Move "run many programs and compare" (the stress core) and recording into `api` as library functions that both the CLI and wasm call in-process. Let the LSP call them in-process too, not by spawning. Measure the wasm size of api+fmt+stress+trace now, before setting the budget.

### H4. The std artifact sits inside the build, which conflicts with the 20 s rebuild loop and leaves the shipped path untested in dev. *Inferred (with measured inputs)*
**Docs:** `design/db.md` §4; `design/std.md` §3a; `design/distribution.md` §8 ("dev builds may read `--std <dir>`"); `requirements.toml` `loop.rebuild` (< 20 s).
**Problem:** The release embeds a std artifact built by running the compiler on std. If the artifact is built in `build.rs`/xtask on each compiler change, a one-line compiler edit pays a std check, which the author measured at 9.4 s and 981 MB. Together with linking a 19–40 MB debug binary, that leaves `loop.rebuild` almost no headroom. If dev builds instead use `--std <dir>`, then dev and tests exercise a different load path from what ships, and the artifact's serialization of every IR and type struct is tested only by release. The artifact cache is keyed by compiler version, so it is invalidated on every rebuild either way.
**Evidence:** the db/std/distribution sections; research summary item 2 (9.4 s, 981 MB); debug binary sizes 19.4 MB (`cpl-dev`) and 40.7 MB (`cpl`).
**Fix:** Key the artifact by (std source hash, artifact-schema hash), not by compiler build. Make one load path in dev and release (always the artifact; `--std` only rebuilds it). Add a blocking round-trip test: artifact load equals a fresh check. Measure `loop.rebuild` now with the planned artifact step.

### H5. Whole-program steps both "never reject" and report user errors. *Verified*
**Docs:** `design/db.md` §9 row line 146 ("Whole-program steps never report an error the typing path did not"); `design/ownership.md` §2 line 24; `design/ir.md` §5a (link errors, and the line 98 row "Link … never rejects").
**Problem:** `ir.md` §5a still lists link-time user errors, such as unresolvable instances and recursion through monomorphization, while three docs say link never rejects. Some errors are inherently instance-level: polymorphic recursion that never terminates, or size/layout overflow of an instance. The design has no place for them, so they will become `CompilerBug` outcomes or be pushed back into `check` heuristics.
**Evidence:** the line references.
**Fix:** List the instance-level error classes explicitly. Either forbid them in the language (a spec rule that `check` enforces, such as no polymorphic recursion) or give link a narrow diagnostic set with codes and cases. Then test "never rejects" as stated.

### H6. The ratchets have several self-service escape hatches. *Verified*
**Docs:** `architecture.md` §Guardrails item 6 (`regress: <case> <why>` in the commit body); `design/guardrails.md` §1 G5 ("worse fails unless the same commit edits the row") and §5a inv 3 (loosen through a `log.md` entry); `design/testing.md` §0a/§0b (`Verdict` order, `Unbuilt` ranked just below `Pass`).
**Problem:** There are three different escape mechanisms, and each is free text the same agent writes in the same commit. `status.tsv` is generated (`--fix`), so "the commit edits the row" happens automatically. Because `Unbuilt` ranks above `WrongOutput`/`WrongError`, an agent can "improve" a failing row by marking a feature unbuilt. Nothing counts or limits how often the hatches are used.
**Evidence:** the quoted sections.
**Fix:** One escape mechanism: a debt ledger file (`case | reason | expires`) whose length is itself a ratchet and shows in `STATUS.md`. G5 compares verdicts semantically (`Unbuilt` < any `Wrong*` for a row that previously passed). Generated status rows cannot carry a regression without a ledger entry.

### H7. The purity, "no std names" and single-implementation guards are text greps that are easy to defeat. *Verified (design), inferred (bypass)*
**Docs:** `architecture.md` §Guardrails items 2–3; `design/guardrails.md` G2/G3/G9; `arch.toml` (`purity_exempt = ["Mutex","std::thread"]` for db).
**Problem:**
- Purity bans names such as `std::fs`, `Instant` and `println!`. It misses `HashMap`/`RandomState` iteration order (guardrails.md lists it, architecture.md does not), `thread_local!`/`static`/`OnceLock` caches, `eprintln!`/`dbg!`, and impurity reached through a dependency.
- The "no std names" guard looks at string literals, so `concat!`, a const table or a hash defeats it.
- G3/G9 "named fn defined elsewhere" scans are defeated by renaming.

Agents optimize against the check they see.
**Evidence:** the guard text; arch.toml lines 14–16.
**Fix:** Enforce purity by construction. Compiler crates are `#![no_std] + alloc` (or forbid `std` through clippy `disallowed_types`/`disallowed_methods` plus `cargo deny` on new dependencies). The determinism test runs every query twice with a different hasher seed and on wasm32. "No std names" becomes a behavioural test: rename a std module and run the conformance suite, which must give identical results. Single implementation is checked by differential tests (O2), not by name scans.

### H8. Query ownership is stated three ways. *Verified*
**Docs:** `architecture.md` §Shape item 2 ("Driver … the only place that defines queries", layer crates do not see the db); `design/db.md` §2a line 40 ("Compiler crates define queries with `Query` impls; only the driver registers them"); `design/items.md` §2 and `design/check.md` §4a (signatures take `db: &Db`).
**Problem:** If layer crates take `&Db`, they depend on `cpl-db`, and the "pure, no db" layering and its crate-edge guard are fiction. If they do not, the item and check signatures are wrong. This decides crate edges, test isolation (`check.md` §5 "testing the checker in isolation") and incrementality.
**Evidence:** the line references; arch.toml today gives `cpl-check` no `cpl-db` edge.
**Fix:** Pick one rule. The pattern that matches the purity goal: layer crates expose pure functions over an `Inputs` trait they define (`trait CheckCx { fn signature(&self, ItemId) -> Arc<Signature>; … }`), and the driver implements those traits with queries. Write the rule into `arch.toml` (no layer crate depends on db).

---

## Medium

### M1. Three backends implement every intrinsic. *Inferred*
**Docs:** `design/backends.md` §1 table ("interpreter … independent of `ops`"); `design/std.md` §2 (intrinsics table); `requirements.toml` `std.stated-costs` (holds "on each engine").
**Problem:** The interpreter is written "from the spec, independent of ops", so every intrinsic exists in Rust twice (interpreter, engine) and once in C++. That triples the work for each new op and for each `ops` bug. `std.stated-costs` asks even the raw-IR interpreter to meet n = 10^6 costs. The interpreter today is 935 lines, so the "independent oracle" barely exists, and its cost is unbudgeted.
**Fix:** Either (a) drop the separate interpreter, make the engine's "reference mode" (no opt, all checks) the oracle, and use a small independent op model (testing §2.5 already has one) for intrinsic semantics; or (b) keep the interpreter but exempt it from cost requirements and put its line budget in G4. Decide explicitly.

### M2. Checking generics once conflicts with ownership and visible costs. *Inferred*
**Docs:** `design/check.md` §1/§4; `design/ownership.md` §3 ("a type parameter is possibly non-copy and view-holding unless bounded"); `requirements.toml` `cost.visible`.
**Problem:** Conservatively treating every `T` as non-copy and view-holding rejects valid generic std code or forces bounds everywhere. That is exactly the friction "the pieces fit together" forbids. Costs and copies are instance facts, so `cpl explain` and the hover cost need per-instance answers that the per-item check never computes.
**Fix:** Put generic-ownership acceptance in a measured requirement (zero-diagnostic std plus a library corpus with no extra bounds). Define an `explain(instance)` query that reads `own::lower` output, and say where hover gets instance facts.

### M3. Missing requirements and components. *Inferred*
**Docs:** `requirements.toml`; `design/components.toml`.
**Missing items:**
- **Emitted C++ compile time** (judge compile limits, plus `cpl build` → g++ latency).
- **Deep recursion / stack** in the engine (DFS at depth 10^6) and in emitted C++ (judge stack sizes).
- **Memory accounting**: engine-reported memory predicts MLE in C++.
- **Floating-point agreement** between interpreter, engine and C++ (x87, fast-math, printing).
- **Interactive flushing semantics**.
- **Running incomplete programs** (goal 4 of `principles.md`).
- **ICE/crash rate** as a ratcheted metric.
- **LSP memory ceiling**.
- **Seeded RNG determinism** for stress across platforms.
- **A judge-profile owner**: the `judge` contract in `architecture.md` has no design doc, and `distribution.md`'s `JudgeProfile {compiler,std,flags,stack_mb,size_kb}` differs from the fields `backends.md` §4 adopts (kept checks, grader widths, float rules). There are two definitions.

**Fix:** Add these with checks. Write `design/judge.md` owning `JudgeProfile` as one struct.

### M4. Diagnostic-quality targets are self-graded. *Inferred*
**Docs:** `design/diagnostics.md` §3–§4; `design/testing.md` §2.2 (99.5% first error on the line, ≤ 2% cascade, on "seeded mistakes").
**Problem:** The mutation operators and their weights are not specified. An agent can reach 99.5% by choosing easy operators. No real-user mistake corpus anchors the numbers.
**Fix:** Freeze the operator set and weights in a data file whose changes count as ratchet loosening. Add a small hand-curated corpus of real contest mistakes (port failures, the friction log) with its own metric.

### M5. Size caps without a feature basis invite feature deletion and code golf. *Inferred*
**Docs:** `architecture.md` §Guardrails item 4 (file ≤ 800, fn ≤ 80); crate caps in `cli.md` (< 6k, today 12.2k), `stress.md` (< 8k, today 17.9k), `lint.md` (< 10k, today 23.8k), `lsp.md`, `check.md`.
**Problem:** Halving crates by fiat with a blocking G4 makes deleting tests or features, or splitting files mechanically, the cheapest way to go green. The caps also disagree with today's arch check (1,200 lines per file).
**Fix:** Make crate caps nightly signals, not blocking. Keep the file and fn caps blocking, with one cap value. Pair every cap reduction with a requirement-coverage check (G8) so features cannot disappear silently.

### M6. Blocking tiers do not gate the agreement requirements. *Verified*
**Docs:** `design/testing.md` §2.4/§2.5 (debug = release only N; C++ agreement on smoke + changed in C); `architecture.md` §Tooling ("every case on all three engines with C++ under sanitizers"); `design/backends.md` §5 (sanitizers nightly).
**Problem:** The architecture promises sanitizer C++ on every case in blocking CI. The testing and backends docs put it nightly, and nightly "never blocks". `build.debug-release-agree` and full `engine.agree` therefore only show up in a non-blocking trend.
**Fix:** Pick one. A practical choice: blocking = engine+interp on all cases plus C++ -O0 on a deterministic hash-sampled 10% that rotates by commit. Nightly failures open a ledger row (H6) that blocks after N days.

### M7. The tool boundary has two definitions. *Verified*
**Docs:** `architecture.md` §Shape ("tools depend on api (fmt on syntax), nothing else"); `design/api.md` §1 (tools may depend on `cpl-api` and `cpl-syntax`); `design/cli.md` §4 inv 5 (no `cpl-syntax` edge) and §2 (`Report: serde::Serialize`, against the `json` component's single deterministic writer).
**Fix:** One edge list in `arch.toml`, generated into the docs. One JSON writer, with serde allowed or not, decided once.

### M8. The query value bound `Eq + Clone` is costly for big answers. *Inferred*
**Docs:** `design/db.md` §2a.
**Problem:** Early cutoff compares whole values. For typed bodies, IR and diagnostics lists, a deep `Eq` on each revalidation can cost as much as the computation. Spans inside values (positions) make values unequal after an edit above them, unless every value is item-relative.
**Fix:** Require `Arc` values with a stored content hash (`Value: Hash`, compare hashes), plus a guard that query values contain no absolute offsets (an O7 counter: recomputations after inserting a blank line at the top of the file = 0 bodies).

---

## Low

- **L1** `architecture.md` §What this keeps: "driver (`cpl-dev`, 14k lines)". `src` is 10,492 lines (14k presumably counts bins and tests). Numbers in the doc that are never checked go stale. *Verified.* Fix: generate them (`cargo xtask gap` now measures the crate line counts).
- **L2** Guardrail 5 (`architecture.md`): "a new `pub` item … needs the arch file to list it". Editing the arch file is as cheap as adding the `pub`. *Inferred.* Fix: a public-surface snapshot diff that needs a `log.md` decision id.
- **L3** `guardrails.md` §7 keeps the `frozen` and `shims` rules "until the old pipeline is deleted", with no expiry check. *Verified.* Fix: an `xtask exit` check that fails while they are still present after the phase.
- **L4** `syntax.md` item splitting at "column 0 outside brackets" bakes a layout rule into the language. It is fine, but say so in the spec (it is a lexical rule users can trip on). *Inferred.*

---

## The 5 changes I would make first

1. **Write one normative stage table and resolve C1, C2 and H8 in it.** For each stage: input/output IR, query key, may it reject, which backend reads it, which crate defines it, and whether it sees the db. Fix the interpreter on `owned` IR. Follow the spec for lends and inferred results (`declared_signature` vs `inferred_result(scc)`).
2. **Make `requirements.toml` the only home of numbers, and give every requirement a real check id before migration** (C4, C5, H1, H2, M6). Generate design budget tables from it. Ban `proof = "gap"` for M1. Restore `cpp.size` = 32 KB per profile with a blocking emitted-bytes counter, and put prelude tree-shaking on the critical path.
3. **Replace "delete first, main may be red" with per-tool cut-over gates** (C3). The old pipeline goes only when each tool's corpus property tests pass through `cpl-api` on the new pipeline and `xtask exit` passes. Main stays green.
4. **Close the escape hatches** (H6, H7, M5). Use one debt ledger as a ratchet. Rank `Unbuilt` below `Wrong*` for rows that passed before. Enforce purity by construction (`no_std`/clippy `disallowed_*`/dependency allowlist, plus a determinism test with two hasher seeds and wasm). Check "no std names" by renaming std. Make crate caps nightly, not blocking.
5. **Settle the in-process tool core and the std artifact path** (H3, H4). Move run-many/compare and recording into `api` so CLI, LSP and wasm share it without spawning. Measure wasm size with them included. Use one std artifact load path in dev and release, keyed by std-source + schema hash, with a blocking round-trip test, and measure `loop.rebuild` with it.
