# Closures: requirements and models, scored against the 40 uses

> Superseded by [closure-proposals.md](closure-proposals.md), which scores four proposals against [closure-enumeration.md](closure-enumeration.md).

Status: proposal, 2026-12-01. This is step 2 of the closure design. It derives requirements
from [closure-uses.md](closure-uses.md) and the product principles, then scores five models
against all 40 uses. It replaces the recommendation in [closure-model.md](closure-model.md),
whose edge-case table still holds.

## Requirements

| # | Requirement | From |
|---|---|---|
| K1 | A passed-down closure can write outer state, and the owner uses that state between calls | uses 7–16, ~300 nested fns |
| K2 | Several closures in one call can share written state | 11–14, 26; std `mo`, `parallel_bsearch`, `offline_over` |
| K3 | A closure kept in a same-scope value doesn't freeze its variables | 3, 21, 23 |
| K4 | Zero cost: no boxes, reference counts or run-time exclusivity checks | principles: zero-cost safety, costs are visible |
| K5 | Checking a call reads only signatures | decision 763 |
| K6 | Real conflicts are errors at compile time | 17 |
| K7 | Captures are field-precise: a lambda reading `self.key` doesn't conflict with writing `self.order` | 29 |
| K8 | A closure over plain or owned data can be returned | 31–35 |
| K9 | Nice to have: a closure owns mutable state (Rust's `FnMut`) | 39, 40; 0 corpus |
| K10 | Nice to have: `Heap(by: v => dist[v])` followed by writing `dist` is caught | 28; 0 corpus |

## Models

- **A, the four lines.** Read captures freeze their sources. A closure that writes is local:
  only called or passed. Write captures are exclusive for the whole call they're passed to.
- **B, in place.** A closure, and anything holding it, stays in its variables' scope. Each
  call, or each use of a value holding it, uses those variables at that moment. An escaping
  closure takes variables at their last use.
- **R, Rust.** `Fn`/`FnMut`/`FnOnce`. A capture is a borrow that lasts as long as the closure.
  Escaping needs `move` or lifetimes. Sharing writes needs `Cell`/`RefCell`.
- **S, Swift.** Closure parameters are non-escaping by default and capture by reference. An
  escaping closure boxes its captured variables (reference counted). Exclusivity is checked
  statically for non-escaping closures and dynamically for escaping ones.
- **C, explicit state only.** Closures never write captures; state is passed explicitly, as
  in std's `track(state, add: (mut S, T) -> ())`.

## Scores

✓ works as written, ~ works after a rewrite, ✗ rejected or unsupported.

| Use | A | B | R | S | C |
|---|---|---|---|---|---|
| 1–6, read-only passed down | ✓ | ✓ | ✓ | ✓ | ✓ |
| 7, 8, DFS and memo writing outer state | ✓ | ✓ | ~ (no capturing nested fns; pass state) | ✓ | ~ |
| 9, mutually recursive parser | ✓ | ✓ | ~ | ✓ | ~ |
| 10, 15, 16, a single writing callback | ✓ | ✓ | ✓ | ✓ | ~ |
| 11–14, 26, closures sharing written state | ✗ | ✓ | ✗ (`Cell`) | ✓ | ~ |
| 17, conflicts are errors | ✓ | ✓ | ✓ | ✓ | ✓ |
| 18–20, 22, 25, 30, stored ops | ✓ | ✓ | ✓ | ✓ | ✓ |
| 21, live formula plus `refresh` | ✗ | ✓ | ✗ (`RefCell`) | ✓ | ~ |
| 23, sweep with the nice API | ✗ | ✓ | ✗ | ✓ | ✗ |
| 24, sweep with explicit state | ✓ | ✓ | ✓ | ✓ | ✓ |
| 27, D&C DP over a sweep | ✓ | ✓ | ~ | ✓ | ~ |
| 28, Dijkstra heap bug caught | ✓ | lint | ✓ | ✗ | lint |
| 29, field-precise captures | needs K7 | needs K7 | ✓ | ~ | needs K7 |
| 31–35, returned closures | ✓ | ✓ | ✓ | ✓ (boxes) | ✓ |
| 36, 37, writing closures in a same-scope container | ✗ | ✓ | ✗ | ✓ (boxes) | ✗ |
| 38, operator table | ✓ | ✓ | ✓ | ✓ | ✓ |
| 39, 40, owned mutable state | ✗ | ✗ (open) | ✓ | ✓ (boxes) | ✗ |
| **Works as written, of 40** | **28** | **36** | **27** | **38** | **22** |
| K4, zero cost | ✓ | ✓ | ✓ | ✗ | ✓ |
| Concepts a user learns | 4 kinds | 1 rule | 3 traits and lifetimes | escaping vs not | none |

S accepts the most uses, but it pays for escaping closures with reference-counted boxes and
run-time exclusivity checks, which K4 rules out. Among the zero-cost models, B accepts the most
(36), and it is the only one that meets K1, K2 and K3 together.

## Recommendation: B, plus field-precise captures

- **Adopt B.** It has the most uses that work as written among zero-cost models, the shortest
  model, and no closure kinds.
- **Add K7 to every model:** a capture is the place the body uses (`self.key`), not the whole
  root, as in Rust 2021. Without it, use 29 fails in A, B and C alike.
- **Add the closure-passing rule:** inside a closure body, calling a fn-typed parameter counts
  as a write to all of the closure's own captures. It closes the hole where a callee passes one
  closure into another (E19 in closure-model.md). Swift's exclusivity rules
  ([SE-0176](https://github.com/apple/swift-evolution/blob/main/proposals/0176-enforce-exclusive-access-to-memory.md))
  restrict passing non-escaping closures to each other for the same reason.
- **Leave K9 for later** (owned mutable state: a closure whose calls need `mut` access to the
  closure itself). Adding it only accepts more programs, and the corpus has none.
- **Cover K10 with a lint.** A warning doesn't change what compiles (decision 767).

What B gives up compared with A: catching the Dijkstra heap bug (use 28) at compile time.
