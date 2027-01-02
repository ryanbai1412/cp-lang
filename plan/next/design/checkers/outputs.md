# The output checker: design

> Status: design accepted by Ryan on 2027-01-01; a first version is on main (see "Where we
> are"). Part of [README.md](README.md), which holds the shared pieces and the decisions.
> **[default]** marks a choice that can change without restructuring. *Measured* numbers
> were run on main on 2027-01-01. Sections 1 to 10 are the design; section 11 is the guide
> for building it.

## Run the inventory

Run `cargo test -p cpl-cases-bin --test diag_rules quality::outputs` and
`cargo test -p cpl-cases-bin --test diag_rules quality::snapshots`, then
`python3 scripts/answer_inventory.py`. Use the same checkout throughout.
`target/quality/observations.tsv` records individual probes. `inventory.tsv`
groups them by feature, role and surface. Check the example column for a probe
ID (source and UTF-8 byte offset, or snapshot name). Do not add the token and
node counts together: a cursor can probe both.

The denominator is the syntax enums, core and tool rule IDs, catalogued
non-retired testable diagnostic codes and public std doc items. A case citing
a rule is not proof that an editor card was tested. A feature outside all
defined contracts gets an explicit open row, not an assumed pass. Other roles
and surfaces can still need designs even on a feature with a passing row.
`passing` means the mechanical contract only, not approval of the prose.
`undesigned` rows include exploratory signals (such as keyword hover).

The current corpus slice is three ports plus a domain and a chain. Hover
observes complete programs. Completion truncates just after the dot; asking
at the start of an existing member would be a different edit. Acceptance
checks the primary replacement, not follow-up imports. A position outside the
first five is a ranking signal, not proof the required method is unavailable.
Domain probes check the title for bounds and docs for indexing or bounds:
weak proxies for [the card](../../../../handbook/design/ux/editor-hover.md).
The snapshot suite compares `cpl check` exit, stderr and JSON panel at the
report boundary, not process IO. Inventory diagnostic reach only counts first
errors in reader snapshots, not every trigger run by the separate registry test.

## 1. The claim this checker exists to make

> Nothing the tool says, anywhere, breaks a written standard; and we can show the list of
> everything it is able to say.

The session checker asks "should this be shown now?", which needs to know what the writer
meant. This checker asks what can be judged **without** knowing that: is the thing shown
true, complete, readable and consistent, whatever the situation.

It has two halves, and the second is the hard one:

1. rules over an output;
2. proof that we produced every output there is.

A rule run over a thin set of outputs is what let past fixes remove an example and leave
its theme.

## 2. The model

**Output.** Any text the tool shows a person: an error, warning, note, help line or fix
title; a hover card; a completion entry and its detail; signature help; a std doc card; a
runtime trap; a command-line message; an error page.

**Template and slots.** Every output is a template with slots: "expected `{type}`, found
`{type}`". Nearly every complaint Ryan filed is a slot filled badly: `Monoid<<error>>`,
`T0`, `List<int range>`, "expected K, found K", 168 methods listed. So the unit of coverage
is not the message. It is **template x slot x the kind of value in the slot**.

**Feature.** Something in the language or library an output can be about.

**Rule.** A named property with the outputs it applies to, a citation to the rubric clause
it enforces, and an output built to break it, so a rule that cannot fail is caught.

## 3. The inventories: what "every" means

Three closed lists, each generated from the source of truth, never hand-kept.

### 3.1 Features

| Source | Gives |
|---|---|
| The grammar | every construct: domain declaration, match arm, lambda, range, decorator, each operator and keyword |
| The language spec | every rule (each already has an id) |
| The std library | every public item |

Each feature appears in **roles**: declared, used, in a type position, as a keyword or
operator token, as a value flowing through a chain.

### 3.2 Templates

Every place in the tool that emits text, recorded by the tool itself: each emission carries
the id of its template and the values of its slots. Coverage is then read from a run, not
guessed from a grep.

### 3.3 Slot values

The kinds of thing that can land in a slot, per slot type:

| Slot | Kinds **[default list]** |
|---|---|
| A type | scalar, optional, tuple, list, map, function, domain, domain-indexed, generic with arguments, a long pipeline type, an alias, a type containing an unknown part, two types with the same short name |
| A name | local, parameter, field, method, std item, item needing an import, private item, operator |
| A list of suggestions | none, one, several, far more than fit |
| A number | 0, 1, many |
| A piece of code | one token, an expression, several lines |

### 3.4 The grid

The report is one grid: **feature x role x surface**, and for messages **template x slot x
kind**. Each cell is in one of four states:

| State | Meaning | Whose problem |
|---|---|---|
| Undesigned | no approved answer exists for this cell | design: write the card (rubric checker) |
| Unreached | an answer is approved, no output hits the cell | this checker: add inputs |
| Failing | outputs hit it and break a rule | the tool: a bug count |
| Passing | | |

Domain hover has a draft target (editor-hover.md, example 7). Distinguish a draft
awaiting approval from a missing design, and measure current behaviour against both
declaration and use cases rather than counting a nonempty title as success.

## 4. Producing every output

| Source | Reaches |
|---|---|
| The session checker's states | every error and every editor answer that real writing and the mistake catalogue produce. One population, one catalogue, shared. |
| Every position of every finished program | hover, signature, completion detail for each feature in each role |
| Static enumeration | every std doc card, every error page: no input needed |
| A trigger per template | the minimal program that makes each template fire |
| Slot substitution | take a trigger, swap the types and names involved for each kind in 3.3 |
| Running programs | traps, limits, judge verdicts |
| Generated programs | whatever cell is still unreached |

The order matters: real sources first, synthetic ones only to close named cells.

## 5. The rules

Six families. The families are the stable part; rules get added inside them.

**A. Nothing internal leaks.** No unknown-type marker, inference variable, placeholder
name, private or undocumented name, internal error code, or debug formatting.

**B. Everything said is true.**
- Every name mentioned exists, is public, and is reachable from where the user is (or the
  output says how to import it).
- Every type shown is one the user could write, and reads back as the same type.
- "Expected X, found Y" never prints two identical texts.
- Every piece of suggested code parses; every machine fix, applied, removes its error and
  adds none.
- The place pointed at is in the user's file, on the token concerned, never inside std.

**C. The shape is right.** Each output has the parts its rubric card requires (for an
error: what, where, why when not obvious, what to do). One sentence per part. At most five
suggestions, related first. Advice is something the user would actually write, never a
stub.

**D. Types are readable.** A shared printer, one contract:
- the user's own spelling and aliases first;
- over a budget **[default: 40 characters or depth 2]**, lead with what the value *is*
  ("a sequence of `Int`") and give the full type second, elided;
- an unknown part is said in words ("not yet known"), never as a symbol;
- two different types never print the same.
This is the long-iterator complaint, and it is one rule for errors and hover alike.

**E. The set is right.** Over all outputs for one input: one error per cause, no
duplicates, stable order, nothing contradicting another.

**F. Surfaces agree.** The command line, editor and playground say the same text. The type
in an error equals the type hover shows for that expression. An error page's example
triggers that error. The same thing is always called by the same word (a glossary, checked).

Plus two that hold for everything: same input, same output; and no output depends on what
was asked before.

## 6. Where rules come from

Only from the rubric (the page of anatomy and approved or rejected examples per surface).
Every countable statement in a rubric card becomes a rule here, and every rule cites its
clause. A complaint from Ryan is handled in this order: which cell was it in; was the cell
undesigned, unreached, or passing wrongly; then fix the card, the inputs or the rule, so
the whole cell fails before the tool is changed.

## 7. Scores and release thresholds

Three numbers, reported together, because any one alone can be gamed.

| Number | Meaning | Release **[default]** |
|---|---|---|
| Designed | cells with an approved answer / all cells | 100% of feature x role x surface |
| Reached | designed cells hit by at least k outputs **[k = 5]** | 100%, or named exceptions |
| Passing | outputs breaking no rule / outputs | families A, B, F: 100%. C, D, E: ratchet to 99% |

Failures are grouped by (rule, template, slot kind) with one example each. Counts ratchet
down; a new failure needs a ledger row.

## 8. What this checker cannot tell us

- Whether an error **should have appeared** at that moment, or is missing. That needs
  intent: the session checker.
- Whether a message that obeys every rule actually **helps** someone fix the code. That is
  the cold-reader checker.
- Whether the rubric is right. That is Ryan's review.

## 9. Decisions for Ryan

| # | Decision | Default |
|---|---|---|
| 1 | The type-readability budget and the "what it is" lead | 40 characters or depth 2 |
| 2 | Suggestion cap | 5 |
| 3 | Who approves a card for an undesigned cell | the lane drafts, Ryan approves, in batches by feature kind |
| 4 | Thresholds in section 7 | as written |

## 10. Build order

1. Template and slot ids recorded at emission; the template x slot x kind report.
2. The feature inventory and the feature x role x surface grid, with "undesigned" filled in
   honestly from day one.
3. Families A and B complete; the type printer contract (D).
4. Slot substitution and static enumeration to close unreached cells.
5. Families C, E, F as rubric cards are approved.

## 11. Building it

Read [README.md](README.md) "Rules for whoever builds these" first.

### 11.1 Where things are

| Thing | Path | Exists |
|---|---|---|
| Rule table, collector, report | `crates/cpl-cases-bin/tests/diag_rules.rs` | yes |
| Report | `target/diag-rules.txt` | yes |
| Counts | `tests/metrics.toml`, keys `diag-rule.<name>` | yes |
| Check, requirement | `diag.rules` in `plan/next/checks.toml`; `diag.meets-the-rules` in `plan/next/requirements.toml` | yes |
| Error codes, one trigger and fix each | `crates/cpl-diag/src/registry.rs` (`CodeInfo`) | yes |
| The error value | `Diagnostic` in `crates/cpl-diag/src/lib.rs`: `code`, `message`, `span`, `labels`, `notes`, `help`, `fixes` | yes |
| Checklist the rules cite | `handbook/guidelines/errors-checklist.md` (R1 to R18) | yes |

Run it:

```bash
cargo nextest run -p cpl-cases-bin --test diag_rules     # about 20 s
less target/diag-rules.txt                                # failures grouped by rule, then cause
diff -u tests/quality/rules.tsv target/quality/rules.tsv  # sample only: rule and program ID
cargo xtask run FILE.cp --check                           # what one program reports
```

The table's shape, which new rules and new output families must keep:

```rust
struct Output { family: Family, seed: String, id: String, text: String,
                diags: Vec<Diagnostic>, elsewhere: Vec<String> }
struct Rule   { name: &'static str, cites: &'static str,
                outputs: &'static [Family], check: fn(&Output) -> Vec<String> }
```

To add a rule: add a row to `RULES`; add an output built to break it to
`every_rule_faults_the_output_made_to_break_it`; run; put the measured count in
`tests/metrics.toml`; extend the oracle text of `diag.rules`. To add a family (hover cards,
std cards): add a `Family` variant and a collector function that returns `Output`s; name
the family in each rule that applies.

### 11.2 Work items, in order

**O1. Group failures by template.** Today groups are by error code. A code can have several
message shapes. As a first step without touching the compiler, derive a template key from
the message by replacing every back-quoted span with a hole, and group by (rule, code,
key).
*Done when:* the report shows the number of distinct templates seen and the ten with the
most failures.

**O2. Truth rules (family B).** Over errors, in this order:
1. every machine fix, applied, parses (exists for some fixes in
   `crates/cpl-cases-bin/tests/habits.rs`; move the check into the table);
2. every machine fix, applied, removes its error and adds none;
3. every back-quoted name in `help` that looks like a method or function resolves in the
   program or in std, and is public;
4. "expected `X`, found `Y`": X and Y differ as text;
5. every back-quoted type parses as a type.
*Done when:* each is a row with a measured count and a breaking output.

**O3. Readable types (family D).** One rule first: a back-quoted type longer than the
budget is a failure unless the message leads with a plain description. Then the fix is in
the shared printer, not in messages: find the function that prints a type for messages and
for hover (they must be one; if they are two, that is the first finding), and give it the
contract of section 5 D. Hover code is the editor lane's: agree the contract with them,
change the shared printer, and let both sides rerun their cases.
*Done when:* the rule has a count, and a unit test of the printer covers each type kind of
3.3.

**O4. The valid-syntax mistake class.** The biggest gap, and it feeds every checker.
Each entry is a function from a correct program to (damaged program, place, intended
repair), applied at every place it fits. Starting entries, each from a written complaint:

| Entry | Transformation on a correct program |
|---|---|
| field called | `x.dist` becomes `x.dist()` |
| method not called | `a.max()` becomes `a.max` |
| wrong callback shape | `sort(by: k)` gets a two-argument comparator lambda |
| optional used as value | remove a `?`, `??` or unwrap from an optional-typed expression |
| unwrap a non-optional | add `?` to a plain value |
| annotation dropped | remove `: T` from a `var` or `let` whose initializer needs it |
| guessed name | replace a method with a synonym from a fixed list (`find`, `chain`, `push_back`, `length`) |
| wrong index space | index a `[D]T` with a plain `Int` where the program used a domain value |
| argument swapped | swap two arguments of different types |
| literal of the wrong type | `0` becomes `0.0`, `"a"` becomes `'a'`, `true` becomes `True` |
| operator of the wrong kind | Bool `^`, `c in "LR"`, `Subset - element` |

Put them beside `kinds()` in `crates/cpl-cases-bin/tests/mutants/mod.rs` as a second list,
typed, since they need the checked program (use `snapshot.file(..)` and the hover or
declaration queries to find typed places). An entry that yields a program that still
checks clean is not a mistake at that place: drop that instance and count it.
*Done when:* the collector has a fourth family with at least 50 outputs per entry, the
report shows each entry's failures, and the counts are in `tests/metrics.toml`.

**O5. Slot substitution.** For each trigger in the registry that mentions a type, produce
variants where the type involved is each kind of 3.3 (optional, tuple, domain-indexed,
long pipeline, alias, unknown part). Most triggers will need a small hand-written
parameterised form; do the twenty codes with the most outputs first.
*Done when:* the template by slot-kind table exists and lists its empty cells.

**O6. Template and slot ids at emission.** The real form of O1: `Diagnostic` carries the
id of its template and its slot values, so coverage is read from a run. This touches every
emission site in the compiler; it is a refactor to agree with the compiler lane, not to
start alone.

**O7. The feature grid.** From the inventory in [README.md](README.md): for each feature
and role, which surfaces have an approved card ([rubric.md](rubric.md)), which have
outputs, which fail. Cheap first version for hover, read-only: hover every identifier and
keyword token of the sampled programs, bucket by the `NodeKind` of the declaration and the
role, and count answers that are empty or only repeat the source text.
*Done when:* the table exists in the report, with "undesigned" for every cell that has no
rubric card.

**O8. More families.** Runtime traps and limits (run each registry trigger whose `mode` is
`run`), std doc cards (`Snapshot::std_docs()`), command-line messages. Editor cards are
added by the editor lane.

### 11.3 Traps

- **A rule that matches text is fragile.** `shows-internal-name` first flagged `T0`
  because it is an uppercase word; the breaking-output test caught it. Every text rule
  needs a positive and a negative example in that test.
- **Back-quoted spans are the slots.** Messages quote code with back quotes; rules should
  read those spans and not scan prose.
- **One mistake, many outputs.** `several-errors-one-mistake` counts programs, the others
  count outputs. Keep the denominators printed next to every count.
- **The pinned sample.** The mutants are read at the commit in `tests/mutations.toml`.
  Never move that pin to change a count. A CI group that runs this test needs
  `.github/actions/fetch-mutations-pin`.
- **Do not fix wording to satisfy a rule.** `first-error-no-help` fails 560 times. Adding
  "help: fix the syntax" to each would zero it and help nobody. Help must name something
  the user can type; if a rule can be satisfied by filler, tighten the rule.
- **Follow-on errors.** Most `advises-todo` failures (156) are a second error caused by a
  syntax error above. The fix is to not report the follow-on, not to reword it.

### 11.4 What to ask Ryan

The decisions of section 9; any rule where two reasonable people would disagree about a
specific output (bring three outputs that pass and three that fail).

## Where we are

Run `cargo test -p cpl-cases-bin --test diag_rules -- every_diagnostic_meets
typed_mistakes quality::slots --nocapture`. See `target/diag-rules.txt` for
the most frequent first messages among failing programs, grouped by code
and rendered text with backtick pairs replaced. Shapes approximate templates
until emitters provide IDs. The whole output can fail because of a later error.

`target/quality/slot-matrix.tsv` covers the expected and found slots of
type mismatches. Each type appears on both sides of a comparison with
`Bool` in an argument, binding and return. Check the original program,
change one reference and require one error. Compare both type names with
the source, allowing alias expansion and the verified array fill alternative
in a binding. The readability check measures type length and nesting only
when the message opens with the mismatch. `tests/quality/slots.tsv` pins the
individual failures. Other templates still need independent slot controls.
