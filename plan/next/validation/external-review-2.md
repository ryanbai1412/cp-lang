# Durability review: will `plan/next` survive a year of many-agent development?

Repo `ryanbai1412/cp-lang` @ `db5555a36` (origin/main, pulled). This is a second pass. It judges the target design as something that must hold for 12 months while many agents add std modules, language features, editor features and judges. Nothing in the repo was edited.

**Labels.** *Verified* = I checked it in the docs or code, or measured it. *Inferred* = my reasoning, not shown.

**What changed since my first pass (`a3582345e..db5555a36`).** Five commits deepened `ownership.md` (+123 lines), `trace.md` (+52), `check.md` (+39), `fmt.md` (+31), `lint.md` (+27), `ir.md` (+25), `items.md` (+3) and `cli.md` (1 line). **`stress.md` did not change** (`git diff --stat` shows no lines), even though the request listed it as deepened.

## The input that drives every ranking: commit rate

| Measure | Value | Label |
|---|---|---|
| Commits since the first one (2026-11-20) | **15,370 in 12 days** | Verified |
| Commits per day | 705 (11-27), 922 (11-28), 484 (11-29) | Verified |
| Wildcard `_ =>` match arms in the next-pipeline compiler crates | check 273, decls 151, own 101, engine 50, link 36, interp 24, opt 18, cpp 18, lower 17 (**688**) | Verified |
| Fan-out of one IR expression variant (non-test files / crates) | `MakeUnion` 18/9, `DomCounted` 12/8, `CallValue` 23/10, `MakeClosure` 22/10, `Widen` 23/10 | Verified |
| Crates that mention the `codeforces` judge | 5 (cli 11 files, contest 3, judge 2, lsp 2, stress 1) | Verified |
| `arch-allow.toml` count **raised** in a commit titled "lower the allowlist" | `inst.rs` 1910 → 1925 in `6eca8701b` | Verified |
| Architecture design trees in the repo right now | `handbook/design/architecture.md`, `handbook/design/v2/`, `handbook/design/next/`, `plan/next/` (+ `decisions.md`, which designs now cite as decisions 755–761) | Verified |

At hundreds of commits a day, a year is on the order of 10^5 commits. A guard that misses 1 change in 1,000 lets about a hundred bad changes through in a year. So I weight "silent" failure modes, where nothing fails and the code just drifts, far above "loud" ones.

---

## Part A: Do the new sections close my first-pass C/H findings?

| # | First-pass finding | Status | Evidence |
|---|---|---|---|
| C1 | Ownership and interpreter at three stages | **Partly closed** | `ir.md` §2/§2a now has one order: `lower → own::check (read-only) → instantiate → link → canonical → own::lower → opt`, with "interpreter runs `Owned`", matching `ownership.md` §2. **Still contradicted** by `backends.md` §1 line 11 ("interpreter \| raw IR") and line 48 ("raw/canonical program -> interp::run"), and by `architecture.md` lines 18 and 86–88 (`check -> own -> lower`; `own` reads "typed bodies"). Three docs, still two answers. |
| C2 | Signature firewall vs spec | **Half closed** | Lends: closed. `ownership.md` §3: "Only signatures and call types decide this, never callee bodies", explicit `lends`/`lends(a)`, T-plainness rule (decision 758). The only body-derived cross-item fact is `Effects` for main-file top-level `var`s, and `items.md` now rejects them elsewhere (decision 761). **Return-type inference: still open.** `check.md` §3a says inference "never crosses an item", but R06.2.3 lets non-recursive fns omit the result type, so a caller needs the callee's body. The new section doesn't mention it. |
| C3 | Delete old pipeline first, main may be red | **Open** | `architecture.md` unchanged. |
| C4 | 68/68 requirements unchecked; numbers drift | **Open** | `requirements.toml` unchanged. The new sections add more unbound numbers (trace: K = 2^16, 25% checkpoint memory, ~10^8 steps/s; lint: 8 rounds, 3-round test; fmt: 100 columns). |
| C5 | `cpp.size` fails on `print(1)` | **Open, and the new design adds pressure** | Unchanged docs. `ir.md` §2a/`ownership.md` §3a step 9 now key instances by call-site ownership modes (see D6), which multiplies emitted bodies. |
| H1 | Trace overhead +20% vs 3×; 16 B/event | **Partly closed** | The checkpoint/re-execution design (§3b) is right: "Checkpoints are never written … re-running from the stored input". But §3a still writes a `read`/`write` JSON line per access, and +20% vs `backends.md`'s "≤ 3×" is unreconciled. ~10^8 engine steps/s is asserted, not measured. |
| H2 | Release keeps checks vs requirement | **Open** | `backends.md` unchanged. |
| H3 | Wasm "api only" vs playground stress/trace | **Open**, now wider | `trace.md` §3d's DAP needs api `show`, `eval` and `stmts_at`, and the playground needs trace too. The api grows further (D7). |
| H4 | Std artifact in the build loop | **Open**, now wider | `lint.md` §3a: library `@lint` patterns "are parsed and checked" when the artifact is built. The artifact gains another responsibility (D8). |
| H5 | Link "never rejects" vs link errors | **Open** | `ir.md` §2a link row: "Fails with: link error with call chain (target 0), `CompilerBug`". `ownership.md` deleted the "whole-program steps do not reject" clause, but `db.md` §9 still has it. |
| H6 | Self-service ratchet escapes | **Open**, and observed in practice | See D2: an allowlist count rose inside a "lower the allowlist" commit. |
| H7 | Purity / std-name / single-impl guards are greps | **Open** | `guardrails.md` and `architecture.md` unchanged. |
| H8 | Query ownership stated three ways | **Open** | The new `ownership.md` §2a is `pub fn check(db: &Db, item: ItemId)`. Today's `arch.toml` gives `cpl-next-own` no db edge and its code reads through `OwnInputs` (commit `0fc02f43d`), so the new design moves *away* from the stated rule that layer crates never see the db. |

**New sections that are genuinely durable** (credit where due): `ir.md` §2a per-pass contracts (reads / removes / adds / verifier / failure mode); `fmt.md` §3a construct table with an O10 sync against syntax node kinds ("a new node kind without a row fails the build"); `lint.md` §3b fix-round termination (static cycle check plus text-hash plus cap); `check.md` §3a fixed coercion order ("nothing else converts"); `ownership.md` §3a's explicit algorithm with stated complexity. These are the patterns the rest of the design should copy (D1).

---

## Part B: Findings ranked by expected cost over 12 months

The cost estimates are inferred orders of magnitude, based on the commit rate above and how often the feature type comes up.

### D1. A new language feature touches about 10 crates, and 688 wildcard arms hide the ones it misses. *Verified (fan-out, wildcards); inferred (cost)*
**Docs:** `architecture.md` §Contracts; `ir.md` §2a; `check.md` §3a; `ownership.md` §3a step 5 ("every statement yields its access set"); `backends.md` §1; `trace.md` §3a (event kinds); `lsp.md` (semantic tokens); `testing.md` §2.8 (generated highlighting grammars).
**What breaks:** A new expression or IR form today appears in 8–10 crates and 12–23 files (table above), and ownership alone uses 7 files. The design keeps that shape on purpose: three backends and two ownership halves each match on the IR. Only `fmt.md` has a "new node kind without a row fails the build" check. Elsewhere the default is a wildcard arm (688 today), so a new variant compiles, falls into `_ => …`, and becomes a quiet wrong answer: an access set that misses a loan, an interpreter that treats it as a no-op, a trace that omits it. The per-pass table in `ir.md` §2a lists responsibilities per *pass*, not per *form*, so nothing says which passes owe a row for a new form.
**Expected cost:** Highest in the review. Every language feature (dozens a year) pays the N-places tax, and each missed place is a late, cross-backend bug that `engine.agree` catches only if a case exercises it.
**Fix now:**
1. A **form manifest** (`forms.toml`): one row per surface form and IR node. Columns: spec rule id, desugar row, checker rule, own access-set rule, interp/engine/C++ handling, trace event, semantic-token kind, fmt row, conformance case ids. An O10-style sync check fails when a form lacks a column.
2. Deny wildcard arms on the IR and AST enums in compiler crates (`clippy::wildcard_enum_match_arm` with a counted allowlist), so adding a variant is a compile error in every place that must decide.
3. Copy the `fmt.md` §3a sync pattern into `own` (access-set table per statement kind) and `trace` (event per statement kind).

### D2. Ratchets compared to the merge base erode within a batch, and the escapes are free. *Verified*
**Docs:** `guardrails.md` §0a/§5a inv 3 (ratchet vs merge base; loosen through a `log.md` entry); `architecture.md` §Guardrails item 6 (`regress: <case> <why>`); `testing.md` §0a (G5 "worse fails unless the commit edits the row"; `Unbuilt` ranked just below `Pass`).
**What breaks:** It already happened. `6eca8701b` "tools(arch): **lower** the allowlist to today's counts" raised `crates/cpl-next-own/src/inst.rs` from 1910 to 1925. Its parent `66056b285` had lowered it from 1975 to 1910, so measured against a base before both commits the push was a net decrease and the `--base` check (`xtask/src/arch.rs:79–89`) passed. With batches landing hundreds of times a day, "only tighten relative to the merge base" means "can loosen as long as someone else tightened in the same batch". Add three free-text escapes, a generated `status.tsv` that "edits the row" automatically, and `Unbuilt` outranking `Wrong*`, and the ratchets turn into a trend nobody watches.
**Expected cost:** Very high and silent: allowlists, status and metrics drift for months before anyone notices.
**Fix now:**
1. Ratchets compare **per commit** (each commit against its parent, for every commit in a push), not per push.
2. **One** escape: a debt ledger (`debt.toml`: item, reason, owner, expiry date). Its row count is itself a ratchet, rows past expiry fail CI, and `STATUS.md` shows it.
3. G5 compares verdicts semantically: for a previously passing row, `Unbuilt` counts as worse than any `Wrong*`.
4. A monthly **erosion report** (nightly job, trend file): allowlist total, ledger length, oldest nightly failure, corpus sizes, wildcard count, crate line counts, and how often each escape was used. It flags any series that moved the wrong way over 30 days.

### D3. The `Backend` interface will break within months: trace, DAP, stress and interactive already need more than `run`. *Verified (docs)*
**Docs:** `backends.md` §1a (`trait Backend { fn run(&self, prog, input, sink) -> Outcome }`, `Entry::Call { item, args }`); `trace.md` §3b ("The engine exposes `snapshot()` / `restore()`"), §3c (replay with "the top-level state it reads"), §3d (`continue`/`next`/`pause` = step control and cancellation); `stress.md` §3 (`run_many`); `RunInput.peer` (interactive).
**What breaks:** The new trace design depends on engine operations that the backend interface does not have: snapshot, restore, run N steps, mute the sink, cancel, and call with a given global state. `Entry::Call` has no globals. Each consumer will add its own side door into `cpl-next-engine`, which recreates the "trace/live in CLI + driver" sprawl the trace design is meant to remove.
**Expected cost:** High. A breaking change to the one interface three backends and four tools sit on, made under feature pressure.
**Fix now:** Make the engine a **session**: `start(prog, RunInput) -> Session` with `step(n)`, `run()`, `snapshot()`, `restore()`, `set_sink()`, `cancel()`, `state() -> FrameView`, and `call(item, args, globals)`. The interpreter implements a subset, declared by a capability set. Stress, trace, DAP and the playground all use this one interface. Mark `Outcome` `#[non_exhaustive]`, and give `Failed` a structured `CheckKind` instead of `message: String`.

### D4. The status schema has three fixed columns and breaks with the first new backend or profile. *Verified*
**Docs:** `testing.md` §0a (`case <TAB> check <TAB> run <TAB> cpp`; `verdicts: [Verdict; 3]`).
**What breaks:** `engine.agree` needs interpreter and engine verdicts separately, but one `run` column cannot say "interp passes, engine fails". The same goes for debug vs release, each judge profile, wasm vs native, and g++ vs clang (all rows of `testing.md` §2.5). The first of these to matter forces a schema change to the file every ratchet, shard merge and agent reads.
**Expected cost:** High, and early.
**Fix now:** Use long format: `case, stage, config, verdict, note`, where `config` is open (`interp`, `engine`, `cpp:gcc13-O2`, `wasm` …). G5 compares per (case, stage, config) key. A view tool prints the wide table for humans.

### D5. Library lints and built-in lints are two rule systems, and the library one will need a breaking extension. *Verified (docs); inferred (pressure)*
**Docs:** `lint.md` §2 (`trait Rule` in Rust for built-ins) and §3a (`@lint(name, from: "<pattern>", to: "<replacement>", holes: "x, b")` for libraries); `requirements.toml` `lint.library-declared` ("a library lint behaves as a built-in").
**What breaks:** Built-ins can use any api fact; library rules are syntactic rewrites over string-encoded patterns. Real lints soon need conditions: "hole is pure", "x not used after", type predicates beyond the hole's type, detection without a rewrite, and data-flow facts. Each will be added as a Rust built-in because the library format can't say it. The parity requirement then erodes quietly, which breaks the principle that std is not privileged. Extending the attribute grammar later breaks every std `@lint`.
**Expected cost:** Medium-high: it grows with every lint, and std modules are a large part of a year's work.
**Fix now:** Design the pattern language once, now. Use structured syntax (`@lint` blocks parsed as CP, not strings), optional `where` clauses over a fixed list of api predicates, and a no-fix "report" form. Write built-ins in the same format wherever they fit. The count of Rust-only rules becomes a ratchet. Version the format inside the artifact.

### D6. Instances keyed by ownership modes couple `own` to link, codegen and size, with no budget. *Verified (docs); inferred (blow-up)*
**Docs:** `ownership.md` §2a (`call_modes: IdMap<CallId, Vec<Mode>>`, "link keys instances by these") and §3a step 9; `ir.md` §2a (`instantiate` reads `OwnFacts.call_modes`; `link` dedupes "instances with equal canonical IR").
**What breaks:** Instance identity now includes `Own | Lend(Read|Mut)` per heap-holding type argument. A generic with k such arguments can get up to 3^k instances per type tuple, and std's sequence adapters (`Filter`, `Map` over places vs temporaries) hit this constantly. Every ownership refinement changes instance keys, and with them C++ bytes, the `cpp.size` gate (already failing, C5) and engine caches. The link dedupe catches only byte-equal canonical IR.
**Expected cost:** Medium-high, and it gets worse as std grows.
**Fix now:** Add a counter: instances per generic item, plus total emitted functions, ratcheted. Prefer a representation parameter (one body handling `Own`/`Lend` through a pointer slot, which `own::lower` (b) already creates) over a separate instance, unless `opt` proves a measured win. State the rule in `ir.md` §2a.

### D7. `cpl-api` becomes the god crate. *Verified (growth); inferred (cost)*
**Docs:** `api.md` §2 (needs N1–N24), §4 ("one module per need"), §10 (adopted `show`, `eval`, `run_many`, `Job`, refactors); `trace.md` §3d (`stmts_at`, `show`, `eval`); `web.md` (wasm depends on api only); `architecture.md` (tools depend only on api).
**What breaks:** Every editor, CLI, trace, stress and playground feature lands in one crate that every tool depends on. Over a year, the "tools depend only on api" rule turns api into the old facade (2,446 lines today) times 5. Every api edit rebuilds every tool, which also threatens `loop.rebuild`. Module boundaries inside it are not guarded (`guardrails.md` G1b only applies above 5k lines). The schema has a `schema` integer (`api.md:174,234`) but no compatibility rule (add-only fields within a version), even though editor extensions ship separately (`distribution.md` §1).
**Expected cost:** Medium-high.
**Fix now:** Split api into a thin core (`Workspace`, `Snapshot`, ids, results) plus per-domain crates (`api-edit`, `api-run`, `api-doc`) that depend on core and not on each other, with module-edge rules in `arch.toml` from day one. Schema rule: fields are add-only within a version, a removal bumps the version, and a test checks that old fixtures still parse.

### D8. The std artifact is a growing dumping ground with a hand-bumped version. *Verified (docs)*
**Docs:** `items.md` §2 (`Artifact { version: u32, source_hash, items }`); `db.md` §4 (key = sources + compiler version; generic IR inside); `lint.md` §3a (lint patterns checked at artifact build); `std.md` (costs, roles, docs).
**What breaks:** Item tables, generic IR, lint patterns, docs and costs all serialize into one blob versioned by a hand-edited `u32`. Each IR or type change must touch the serializer and remember to bump the version. Forgetting it gives a stale-artifact bug, which the repo's knowledge notes record as a past incident class (stale embedded std).
**Expected cost:** Medium. It is paid on every IR or type change, and failures are confusing.
**Fix now:** Derive serialization, and compute the artifact version as a hash of the serialized type schema at build time, so there is no manual version. Split the artifact into sections (items, IR, lints, docs) with independent hashes, and add a blocking round-trip test (artifact load = fresh check on std). This also closes H4's "dev path differs from release path".

### D9. The input model is a flat list of `read()` sites and will break on real problem shapes. *Verified (docs); inferred (pressure)*
**Docs:** `check.md` §3a ("`input_model(root)` walks the `read()` sites of the main program in order and records each site's type, range and length expression"); `stress.md` §1/§3 (generates from it).
**What breaks:** Multitest loops, reads that depend on earlier values (`n` then `n` lines; `if t == 1 read x`), trees and graphs (connectivity, no duplicate edges), permutations, and interactive protocols don't fit an ordered list of sites. Each new problem shape will grow `InputModel` in an ad-hoc way, or get pushed into `@gen`. The type is part of the api and of stress, so changing it later is a breaking change.
**Expected cost:** Medium. It hits the WA loop (Milestone 1 step) on every unfamiliar problem.
**Fix now:** Define the input model as a small structured grammar: sequence, repeat(count expr), choice(cond), plus a constraint list with named structure constraints (tree, permutation, distinct). Derive it from the reader's control flow, and make `@gen`/`@constraint` the declared extension point. Put it in the spec as a chapter.

### D10. Judges have no owner; adding one touches 5+ crates and two struct definitions. *Verified*
**Docs:** `architecture.md` §Contracts (`judge` row); no `design/judge.md` in `components.toml`; `distribution.md` §2 `JudgeProfile` vs the fields `backends.md` §4 adopts.
**What breaks:** `codeforces` already appears in 5 crates. Each new judge (AtCoder, Yandex, CSES, IOI graders, a Kattis profile) means editing CLI, contest, judge, LSP and stress, plus reconciling two profile shapes.
**Expected cost:** Medium (several judges a year, each a scattered edit).
**Fix now:** Add `judges.toml` as data with one reader in `cpl-judge`. One `JudgeProfile` holds compiler, std, flags, stack, size limit, kept checks, grader widths and float rules. Add an O10 sync check, and a guard that no crate other than `cpl-judge` contains a judge name.

### D11. Nightly "never blocks", so performance and agreement drift for a year. *Verified (docs)*
**Docs:** `guardrails.md` §2 ("nightly … never blocks"); `testing.md` §2.4/§2.5/§2.12 (debug = release, sanitizers, `cpp.speed`, real judges, `accept.friend-run` weekly: all N).
**What breaks:** Every wall-clock budget, sanitizer finding, debug/release disagreement and the M1 acceptance run live only in a trend file. With hundreds of commits a day, the commit that caused a regression is lost in a day, and the trend becomes noise.
**Fix now:** A nightly failure automatically opens a debt-ledger row (D2) with a 7-day expiry. Once expired, it blocks CI until fixed or re-justified. Bisect automatically to a commit range.

### D12. Ratcheted metrics have ratchet-free denominators. *Inferred*
**Docs:** `testing.md` §1 (inputs I2 corpus, I5 mutation operators, planted-bug corpus in §2.11, O6 metrics); `diagnostics.md` §3–§4.
**What breaks:** Completion recall, the cascade rate, first-error-on-line, the stress bug-find rate and lint noise are all ratios over sets that agents can edit. Dropping a hard program, operator or planted bug "improves" the metric, and no guard notices.
**Fix now:** Corpus manifests are append-only (removal counts as loosening and needs a ledger row). Metrics report numerator and denominator, and both are ratcheted.

### D13. Five design trees will exist side by side unless adoption deletes the others. *Verified*
**Docs:** `architecture.md` §Guardrails item 8 ("this file becomes `handbook/design/architecture.md` … archived"); the design docs now cite `decisions.md` ids (755–761) as normative.
**What breaks:** Today `handbook/design/architecture.md`, `v2/`, `next/`, `plan/next/` and `decisions.md` coexist. The 20 design docs are prose full of numbers and "today" counts (`cli.md`: "today 12.2k"; trace: K = 2^16), which go stale the week they're written. Agents will cite whichever doc they read first.
**Fix now:** When the design is adopted, delete the other trees in the same commit (not "archive later"), and add a guard that fails if more than one architecture doc exists. Every number in a design doc is either generated from `requirements.toml` or the trend file, or marked `(as of <sha>)` and excluded from guards. Decisions referenced by the spec move into the spec.

### D14. Trace and DAP ids are statement-index paths, so breakpoints and recordings shift on every edit. *Verified (docs); inferred (cost)*
**Docs:** `trace.md` §3a ("`StmtId` = (item path, statement index path within the item)").
**What breaks:** Inserting a statement shifts every later id in the item. DAP breakpoints after an edit-and-rerun, saved demo traces on the site, and `replay_call` on an edited program all need re-mapping that the design doesn't specify. Low cost per incident, but it recurs.
**Fix now:** Key statements by stable syntax ids (item path plus a node anchor hashed from content and position within the parent), or keep a recording-to-tree diff map. Record the source text hash per item, not per file.

---

## Part C: Guardrails that will be gamed over 12 months, and what would catch it

| Guardrail | How it erodes | What catches it |
|---|---|---|
| Allowlist "only falls" vs merge base | Raises inside a batch that also lowered something (observed: `6eca8701b`) | Per-commit comparison (D2) |
| `regress:` / `log.md` / "commit edits the row" | Free text written by the same agent in the same commit | One debt ledger with expiry and a size ratchet (D2) |
| `Unbuilt` ranked above `Wrong*` | A failing row "improves" to unbuilt | Semantic G5 (D2) |
| Size caps (file 800, fn 80, crate caps) | Mechanical splitting, deleted tests, features dropped to meet caps | Crate caps nightly only; requirement coverage (G8) must not fall when lines fall |
| Purity by name grep | `thread_local!`, `OnceLock` caches, `HashMap` order, impurity through a dependency | `no_std`+alloc or clippy `disallowed_*`; two-hasher-seed determinism run; wasm32 build (first pass H7) |
| "No std names" literal grep | `concat!`, const tables | Behavioural test: rename a std module, conformance unchanged |
| Single-implementation name scans (G3/G9) | Rename the duplicate | Differential tests (O2) on the fact, not on names |
| O7 counters as budgets | Work moved outside the counted query, such as lazy caches | Counter plus nightly wall-clock with auto ledger row (D11) |
| Corpus-based O6 metrics | Denominator edits | Append-only manifests (D12) |
| Wildcard arms | New variants handled by `_` | Deny wildcard on IR/AST enums (D1) |
| `AGENTS.md` ≤ 150 lines | Rules move into unguarded docs | Guard: every normative rule lives in `AGENTS.md` or a guard's message, nowhere else |
| Nightly never blocks | Trend ignored | Auto ledger rows with expiry (D11) |

A meta-guard covers all of these: the **erosion report** (D2 item 4) plots every ratchet's slack and every escape's use over time. It is the only thing that catches a guard that is technically green but trending the wrong way.

---

## The 5 changes that buy the most durability

1. **Form manifest plus exhaustive matching** (D1). Add `forms.toml` with one row per surface form and IR node, mapping to every pass, backend, tool and case, sync-checked like `fmt.md` §3a. Deny wildcard arms on IR/AST enums in compiler crates. This turns "touch N places" from a memory test into compile errors and a failing table check.
2. **Per-commit ratchets, one expiring debt ledger, and an erosion report** (D2, D11, D12). Compare every commit to its parent. Replace `regress:`, `log.md` loosening and row edits with one ledger whose rows expire. Nightly failures open rows automatically. Corpora are append-only. A monthly trend flags any guard drifting the wrong way.
3. **Fix the two interfaces that will break first** (D3, D4). Replace `Backend::run` with a session API (step, snapshot, restore, call with globals, cancel, capabilities) and make `Outcome` non-exhaustive with structured failures. Switch `status.tsv` to long format `(case, stage, config, verdict)`.
4. **Derived versions at every serialized boundary, and a split api** (D5, D7, D8). Compute artifact and lint-format versions from schema hashes, with sections and a round-trip test. Give the JSON schema add-only rules and old-fixture tests. Split `cpl-api` into a core plus per-domain crates with module edges set in `arch.toml` from day one.
5. **One data source for stages, numbers and judges, with the other trees deleted** (C1/C4/C5/H2/H8 remainder, D10, D13). Generate the stage table (`ir.md` §2a is the right base), every budget, and `JudgeProfile` (`judges.toml`) from data into all docs. Fix the leftover contradictions in `backends.md` and `architecture.md` and the db edge for layer crates. Delete `handbook/design/v2`, `next` and the old `architecture.md` in the adoption commit.
