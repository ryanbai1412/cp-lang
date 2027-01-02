# D. Infer domain parameters from signatures

Ryan decided that both `fn a(g: G<V>)` and `fn a<V>(g: G<V>)` infer
`V` when `G` uses its parameter as a domain. An edit confined to a
function body must never change its domain parameters or another
function's. PLAN 2.7 records the original measurements.

## Implementation

1. In `decls/domains.rs` start from the fn's bounds (including the
   owner's), receiver, parameters and result. Follow domain slots in
   struct declarations and product arguments. Track visited struct
   slots and supertraits so cycles terminate and long paths work. Keep
   the caller obligation for a key stored by the owner and the range
   impl's implicit self bound. A trait parameter used in another
   method's signature contributes nothing to this fn.
2. Compare against the previous inferred set. Check each class of
   difference in std, the corpus and conformance cases. Migrate
   declarations that really require a bound. A method name alone
   proves nothing (`Positions.count` is one example). For a genuine
   body-only use, point to the parameter and suggest the written
   `Domain` or `Ordered` bound. Verify any offered edit by rechecking.
3. Remove the body scan, method propagation, trait loop and
   `ordered_params` in the checker, signatures, persistence and reads.
   Remove the generic item hash in `decls/inputs.rs` and body collection
   in `decls/collect.rs`. Record shapes, literal unions and local
   declarations still contribute inputs. Keep value parameters and
   implicit type parameter discovery.

## Gates

- Exercise both spellings above, result and receiver positions, product
  keys, stored keys beyond eight edges, cycles and supertraits. Check
  the old false positives for a same-named method and sibling body.
- Assert that editing a generic body leaves `Declared` cached and
  editing a signature changes the answer. Run the declaration, artifact,
  scope, early cutoff and front equality tests, checker and items tests.
- Check every std module with `cpl-dev --std-modules std`. Compare
  corpus diagnostics to the baseline, run edited ports and conformance
  cases, and review any changes in caller obligations, diagnostics,
  lowering and emitted code. Update the language handbook and spec
  together. Run the architecture and work checks before landing.

## Results

The comparison used the frozen compiler immediately before D with its
original inputs and the migrated compiler with the changed std and
fixtures. Of 869 ports, 603 matched byte for byte and 265 differed in
locations, generated names or ids with equal emitted C++. The remaining
port (ioi25_worldmap) gave the same three range diagnostics at moved
locations. The old checkout needed corpus/cp.toml and corpus/lib for
sac22cc4jp3. The two runnable changed ports agreed on all 16 inputs.

Of 603 selected conformance files, 541 matched exactly, 59 differed in
locations, generated names or ids, and stepping-needs-ordered gained the
bound fix. The two library-domain-count-trap fixtures require the case
harness to supply their inline module. The batch compiler reported the
missing module at moved locations. The harness passed all 36 edited
cases with C++ enabled. All 63 std modules checked cleanly. SegTree
keeps Positions for size and cut operations, with Domain on methods
using ordinals or calling those methods. Int supplies both traits.
