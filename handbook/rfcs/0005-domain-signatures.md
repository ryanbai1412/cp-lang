# RFC 0005: Infer domain parameters from signatures

| | |
|---|---|
| Owner | check |
| Status | Accepted by Ryan, 2027-01-01 |
| Ryan to review | no |
| Changes | `handbook/language/traits-and-generics.md` |

## Summary

The compiler learns which parameters are domains when it reads a
function's signature. Editing a body preserves that answer.

## Problem

An unrelated trait can provide `D.count`. Treating the spelling alone as
evidence of a domain could change which calls worked, even in a sibling
method. Checking a caller also required reading the callee's body.

## Proposal

Given `struct G<V>(data: [V]Int)`, both `fn a(g: G<V>)` and
`fn a<V>(g: G<V>)` infer the domain of the stored key. Use receiver,
parameter and result types and the function's own and inherited bounds.
Write `fn size<D: Domain>() -> Int = D.count` when only the body needs
the capability. A step such as `d.next` requires `Ordered`.

## Cost

Some helpers need a bound. When a local parameter can be edited, the
editor can insert the missing bound. Compare the standard library and
corpus to measure the migration and check declaration reuse on body edits.

## Alternatives

Requiring a written bound on every key repeats the table's type.
Inferring from every method makes an unrelated edit change the interface.

## Prior art

Rust checks generic functions against declared trait bounds and derives
some lifetime bounds from the signature's types. CP Lang uses the same
boundary for the domain information carried by table types.
