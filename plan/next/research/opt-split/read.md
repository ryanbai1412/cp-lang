# What was read for this plan

At main `c00fe744f3`.

**Line by line.** All of `cpl-opt`; engine `compile.rs` and
`peep.rs`; the C++ emitter's main files including `regions.rs`,
`values.rs`, `assemble.rs`; `cpl-own` `lower`, `drops`, `pointers`,
`lend*`, `calls`; `cpl-ir/src/verify.rs`.

**Signatures only.** `cpl-ir/src/verify/{availability, handoff}.rs`.

**Not read.** C++ `tokens.rs` and `tokens/*`, `glue.rs`,
`runtime.rs`; the engine's runtime loop; the interpreter; the
error-checking half of `cpl-own`.
