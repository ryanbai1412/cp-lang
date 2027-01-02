# The session checker: design

> Status: core tests below; design accepted on 2027-01-01. Part of [README.md](README.md),
> which holds the shared pieces and the decisions. Written from first principles; what
> exists today is only in the appendix. **[default]** marks a choice made so the design is
> whole; each can change without restructuring. *Measured* numbers were run on main on
> 2027-01-01. Sections 1 to 12 are the design; section 13 is the guide for building it.

## Executable coverage

Run `cargo test -p cpl-cases-bin --test diag_rules quality::sessions::paths -- --nocapture`
to enumerate the whole checkout and execute one port per path kind. Set
`CPL_NEXT_ONLY=ccc20s1/forward` to replay a single exact ID. Nightly runs the
same tests with `--profile ci` and `CPL_RECOVER_ALL=1`. Use `CPL_NEXT_SHARD=1/128`
with the latter for a small local slice, never as evidence for the whole sweep.

Every port contributes forward and outside-in writing, duplicate-line paste with
undo/redo, mid-file backspace, a name replacement, and deleting/restoring a line
with one, two or three independently broken functions. The anchor is the middle
identifier. For each available revision kind, take the first intact argument,
call, parameter, record field, match arm or intermediate chain step from the
finished program's tree. Remove it with the suffix in place, restore the first
character when possible, then the whole fragment and return to the anchor.
Removing a chain step leaves both dots. Each kind needs 200 planned states
and a sample in the change gate. See `target/quality/path-coverage.tsv` for
planned ports and frames by kind. All five answers are read at each checkpoint.
Each distinct state, even halfway through a broken edit, must agree with a
fresh open on all five answers. Revisiting it must reproduce them. Only clean
starting programs are oracles for the planted errors, which must be type
mismatches at the exact planted tokens. Compare with a healthy version of the
same added functions, keeping every name and offset in scope. Hover, completion,
signature and original highlights must agree before deleting the line.
A rename may be legal, not a known error.
These are synthetic **bulk edit** paths, not recordings or character-wise typing.

The `target/quality/path-manifest.tsv` fingerprint covers ordered UTF-8 buffers
and byte cursors, excluding names. It counts generated paths, never passes.
`paths-full-all.tsv` contains rows only for paths actually completed, with clean
or broken control, lines, wall time (includes fresh comparisons; first path pays
the final control) and per-frame microseconds for applying the edit, querying
all answers and checking ranges, excluding the independent open. This is
not a key-to-paint measurement. Compare only artifacts from the same revision.

`cargo test -p cpl-cases-bin --test diag_rules quality::sessions -- --nocapture`
exercises the core `Workspace` (not a browser or LSP proxy). `tests/quality/*.tsv`
names individual failures. A key after the tab is the problem and byte offset, or
the scenario and edit/damage index. The positions are UTF-8 boundaries, not LSP columns.

- Linear typing: observe each character, including newlines, in contest ports covering
  sort callbacks, optional DP and tree rerooting. Query all five surfaces on `(`, `,`,
  `.`, newline and EOF (every character with `CPL_RECOVER_ALL=1`), diagnostics always.
  Strip only the initial source/solution
  comments. Off-line and same-line counts are indicators on the full diagnostic list,
  not proof of what a debounced editor paints.
- `target/quality/typing-causes.tsv` groups failures by rule, cause and set of
  codes, with the first reproducing frame. Each failed rule counts a frame
  once. `away` uses only earlier errors, `local-cascade` only the cursor line,
  `finished-line` the whole file. `mixed` means both tags contributed.
  A `wrong` tag says the code **can** report mistakes, not that this prefix
  contains one. No row is removed from the typing baseline by its tag.
- `an_unfinished_construct_does_not_hide_an_independent_mistake` crosses every
  absence trigger in the registry with a type, name and syntax mistake on
  either side. Both repairs must work independently. The core must preserve
  both full diagnostics, including labels and edits, exactly once. This
  protects `cpl check` and Run; it is not a test of editor display timing.
- Wrong turns: make each catalogue substitution in a binding; start another function,
  complete it, undo and repair. Compare the whole first error, including fixes.
- Background damage: hold the same declarations in scope for both runs, varying only
  the unrelated bodies. Changing the declaration list instead would legitimately
  change completion. Query even when there's code to the right of the cursor.
  Splice the offered edit, compare the resulting state with an independently
  written token, and undo. A missing candidate cannot count as an acceptance.
- Named completion reports (`quality::sessions::insertions`): start from a
  checked program, with its intended name and any import marked independently
  of the completion engine. At each partial prefix leave the rest of the
  program in place. Also try EOF at the trigger (two letters for declaration
  keywords and auto-imports, otherwise zero). The inverse report uses `rev`
  as one legal insertion, not a claim that the extra dot meant `rev`.
  Score availability, then rank among offers, then the exact text from all
  edits. With the full token still present (`inside`), silence is fine;
  an offered edit must not duplicate the suffix. This last check measures
  whether the raw edits suffice, **not** whether a particular client repairs
  prefix-only edits. Compare the accepted buffer to a fresh open and undo,
  even if the resulting text was wrong. IDs end with the byte length of the
  prefix. Never count an unavailable item as an edit that worked.
- Hostile edits: move the cursor without resubmitting text. Query a fresh file in
  reverse cursor order, comparing diagnostics, completion, hover, highlights and
  signature help while damaged. Check UTF-8 ranges and the hover revision before
  excluding that stamp (not the declaration) from equality. In-token edits also
  exercise undo/redo and preserve an unrelated error above the edit.

The remaining sections describe the target. No recording, cursor-dependent diagnostic
suppression or change to production editor behaviour is implied by this test.

## 1. The claim this checker exists to make

> Over N simulated solving sessions that cover the language, the tool never showed the
> writer something wrong, and showed every real mistake once, in the right place, promptly.

Every other checker judges a finished artefact. This one judges the time in between, which
is where a contest is spent. The mission says to judge the whole attempt, including
revision: the DP that needs another dimension, the first idea that was wrong. So the unit
under test is not a program. It is a **session**.

"Replay real programs" undersells it. A program has no order, no wrong turns and no
revisions. The name from here on is the session checker.

## 2. The model

Five terms. Everything else follows from them.

**Intent.** What the writer is trying to produce: a correct final program, plus, for some
sessions, mistakes they will make on the way and how each gets resolved.

**Path.** The sequence of editor actions that gets there: type a character, accept a
completion, Enter, backspace, move the cursor, paste, undo, apply a fix.

**Session** = intent + path. It is a file, it has a name, and it replays exactly.

**State.** The buffer and cursor after each action. A 40-line solution is a few thousand
states.

**Surface.** Anything the tool shows or does in a state: errors, the completion list,
signature help, where Enter puts the cursor, hover, highlighting, go-to-definition, what
Run does, and how long each took.

The central idea:

> Compare against known intent where possible. Elsewhere check invariants, not a guessed
> intention: the same prefix may lead to several valid programs.

We know what the writer types next, so we know what completion must offer and where the
cursor should land for a scripted edit. Completion rank is a population metric, not proof
that the writer's next token was the only legal one. Classify suspicious errors away from
the cursor separately from proven false positives.

## 3. What "right" means, per surface

A state is one of three kinds, decided by intent, not by the compiler:

- **On track**: the buffer is an unfinished piece of a correct program. Nothing is wrong.
- **Off track**: the buffer contains a mistake the session put there on purpose.
- **Recovered**: the mistake has just been resolved.

### 3.1 Errors

The rule is not "no errors while typing". A real error in the middle of the file must show
whether or not the writer has noticed it. The rule is: **never blame finished code for what
is only unwritten, and never let unwritten code hide a real error.** That needs three cases,
told apart by intent and by where the cursor is.

| Case | Example | Right answer |
|---|---|---|
| Something is wrong | a type error on line 12, cursor on line 30 | Always shown: one error, on the mistaken token, first in the list. It stays, with the same wording, whatever is typed elsewhere. |
| Something is missing where the writer is working | the function the cursor is inside has no `return` yet; the `match` it is inside has no fallback arm yet | Quiet. At most one marker at the cursor saying what is still expected. Never an accusation such as "expected `Int`, found `()`". |
| Something is missing and the writer has moved on | a function left without a body, cursor now in another item | Shown once, worded as missing ("`f` has no body yet"), with no follow-on errors at its callers. |

**How the tool tells these apart (agreed with Ryan, 2027-01-01).** Not by guessing intent.
Each error code carries a fixed tag in the registry, "wrong" or "absent". An absent error is
held back only while the cursor is inside the block it is about. Everything else shows as
the command line shows it. The rule only delays: leaving the block or pressing Run shows
everything, and `cpl check` always shows everything. The checker counts both directions:
false errors on unfinished code, and real errors delayed or missed, which must be zero.

"Where the writer is working" means the innermost unfinished construct that contains the
cursor, and everything enclosing it **[default]**.

| State | Right answer |
|---|---|
| On track | Only the second and third cases can occur, and they behave as above. |
| On track, after a pause or leaving the line **[default: 250 ms / line leave]** | Nothing on a finished line, unless a block or bracket is open; then exactly one marker naming what is open. |
| Off track | Exactly the session's mistake, as in the first case, while the writer keeps typing. Unfinished code below it adds nothing to the list above it. |
| Recovered | The error is gone on the next update and nothing new appeared. |
| Any | An error never appears and disappears while the writer types somewhere it does not point. |

### 3.2 Completion

| Right answer |
|---|
| The token the writer types next is offered, within the top k **[default: top 1 at 80%, top 5 at 98%]**. |
| Accepting it produces exactly the text of the final program, brackets included. |
| Nothing offered would fail to check if accepted. |
| The list does not open where the writer is naming something new (a binding, a parameter). |

### 3.3 The rest

| Surface | Right answer |
|---|---|
| Signature help | Shows the callee the final program calls, with the parameter being written active. |
| Enter and indentation | The cursor lands in the column where the final program's next line begins. Pairs close so that typing the final text produces the final text, never a doubled bracket. |
| Hover, go-to-definition | On any finished name, equal to the final program's answer, unless the unfinished part is what that name depends on. |
| Highlighting | Finished lines do not change colour while another line is typed. |
| Fixes | In an off-track state, applying the offered fix yields the session's intended text. |
| Run | In an on-track state that is a complete program, runs. Otherwise says what is unfinished, once. |
| Time | Every answer within budget **[default: 50 ms p95 per keystroke]**. No panic, ever. |

### 3.4 Two laws that hold for every surface

These are what make the table short. Any new surface inherits them.

1. **Non-interference.** Editing one place changes answers only for what depends on that
   place. Everything else is identical before and after.
2. **Convergence.** When the buffer equals the final program, every surface equals a fresh
   tool opened on that program. No history leaks.

## 4. Where sessions come from

Six sources, the first four in order of trust. All produce the same file format.

### 4.1 Recorded: what a person did

The playground and the extension record the action sequence of a solve, locally, on
request. The final accepted buffer is the intent; pauses mark where the writer stopped to
read. This is the only source that contains habits nobody thought to simulate.

Use: as ground truth for the typing model (4.2), and as sessions in their own right.
Twenty is enough to start; it is a calibration set, not the bulk.

### 4.2 Reconstructed: a final program plus a typing model

Most sessions. Take a correct program and generate paths to it.

**Writing orders**

| Order | What it is |
|---|---|
| Linear | top to bottom |
| Skeleton first | signatures and loop headers, then bodies |
| Outside in | write `f()` then fill the arguments; write the chain then the lambdas |
| Use before define | call a helper, then go write it |

**Revisions**, each a finished program turned into another finished program:

| Revision | Example |
|---|---|
| Insert into a chain | add `.filter(...)` between two steps |
| Wrap | put a block inside a loop, an `if`, a function |
| Add a dimension | `dp[i]` becomes `dp[i][j]` everywhere |
| Change a return | a function now returns a position, or an optional |
| Add or remove a parameter, field, match arm | |
| Rename, retype | change `Int` to `Int64`, a list to a map |
| Delete and rewrite | replace a loop by a pipeline |

A revision is defined on syntax nodes, so the list of places it can apply to is closed and
enumerable. Real revision shapes come from two measured sources: 474 of the corpus problems have
more than one judge submission (*measured*; in C++ and Java, so they show what changes, not
how CPL is typed), and the edit history of the ports.

**Mechanics**, applied to any order or revision: character by character, so half-typed
names exist; auto-closed pairs; accepting completions versus typing in full; backspace
runs; paste; undo.

### 4.3 Wrong turns: a final program plus a mistake

Your feedback is mostly about a first guess that was wrong. These sessions reproduce that.

1. Take an on-track path.
2. At a chosen point, the writer types a mistake from the catalogue instead.
3. They continue for a few actions, notice, then resolve it by applying the fix or by
   retyping.

The catalogue is one list shared with the other checkers, in three classes:

| Class | Examples |
|---|---|
| Slips | missing colon, extra comma, `..` for `.` |
| Habits from other languages | `a.size()`, `True`, `sort(by: (a, b) => ...)` |
| Wrong idea of the API or types | calling a field, `abs(?x)`, `?Int - Int`, a dropped annotation, a guessed name such as `.find` |

Every complaint Ryan files becomes a catalogue entry, then a generator, so it is
applied at every place in every program where it can occur, not only where he met it.

### 4.4 Generated: filling what the population lacks

Where coverage (section 6) has an empty cell that no real program reaches, a generator
builds a small valid program from the grammar and the std signatures that reaches it. Lowest
trust, used only to close named holes.

### 4.5 Damaged backgrounds

Real files are rarely clean around the cursor. Any session from 4.2 or 4.3 can be run over
a background carrying 0, 1, 2 or 3 independent mistakes or unfinished pieces elsewhere in
the file, drawn from the same catalogue.

The right answer is still known, by non-interference (3.4): whatever at the cursor does not
depend on the damaged part must equal its answer over the clean background. Completion after
`a.b().` is the same list whether or not a function twenty lines down is broken. Each
background mistake keeps its own one error, and the count of errors is the count of
mistakes.

Where the cursor does depend on the damage (the broken function is the one being called),
the right answer is weaker: the best answer the undamaged part of the declaration supports
(a signature that parsed still gives its parameters), and never an internal placeholder.

### 4.6 Sessions with no intent in the middle

Some editing is not on the way to anything: paste over a block, delete half a function,
comment out a region, undo, redo, type inside a string or a comment, put the cursor in the
middle of a word, duplicate a line. Plus random edits, and a fixed edge list applied to every
program: empty file, whitespace only, cursor at offset 0 and at the end, CRLF and lone CR,
non-ASCII and combining characters, a 2000-character line, 500 nested brackets, an
unterminated string running to the end of the file.

There is no "next token" to compare against in those states. Four things still must hold:

1. no panic;
2. every answer within its time budget, and time grows no faster than linearly in the input;
3. non-interference: code the edit did not touch, and that does not depend on it, keeps
   its answers;
4. reversibility: undoing back to an earlier buffer gives exactly the earlier answers.

These sessions start from real programs, and end by undoing to the original, so convergence
(3.4) is checked on every one.

## 5. The program population

The session checker is only as representative as the final programs it aims at. Today's
corpus is treated as a pool of candidates, not as the population.

**What the population should be**

| Part | Why | Weight **[default]** |
|---|---|---|
| Solutions written by a person in CPL | the real thing | highest |
| Solutions that pass an idiom bar | how the language is meant to be written | bulk |
| Docs and Learn examples | what a newcomer types first | every one |
| Std library source | exercises generics, traits, domains | every file |

**The idiom bar.** A solution is admitted when it checks, passes its tests, is within a
constant factor of the reference for speed, and is graded "I would write this". Grading
starts with Ryan on a random sample of 30, each with one line of why. Those reasons become
countable tells (for example: an index loop where a pipeline reads better, a raw `Int`
where a domain exists), and the tells grade the rest. Ryan re-samples when the language
changes. Until that exists, "idiomatic" is unmeasured and the doc says so.

**Measured today, for orientation only:** 869 solutions, 828 check clean, median 36 lines,
all written by agents, 16 recorded as exemplary. Share of solutions using a feature: raw
`a[i]` 79%, index loops 40%, pipelines 35%, `match` 7%, generics and traits about 1%. So
the pool is broad in problems, unproven in style, and thin exactly where Ryan's feedback is
(matching, traits, generics).

## 6. Coverage: how we know the space is covered

"Systematic and complete" has to be a number. A state is classified by:

| Axis | Values |
|---|---|
| Construct being edited | every node kind in the grammar (closed list) |
| Progress through it | at its start, inside a token, between tokens, just closed |
| Where it sits | top level, function body, lambda, call argument, match arm, type position |
| Action | each mechanic and each revision of 4.2 |
| State kind | on track, off track by catalogue class, recovered, no intent |
| Background | clean, or 1, 2, 3 damaged places elsewhere |

A **cell** is one combination that the grammar allows. Coverage is the share of cells with
at least k states **[default k = 20]**. The report lists every empty cell by name. An empty
cell is closed by adding programs (section 5) or a generator (4.4).

Two further coverage lists, both closed:

- every public std item appears in some session as the thing being typed;
- every catalogue entry is applied in every context where it is grammatical.

Completeness is then stated honestly as: complete over the grammar, the std surface and the
catalogue; open-ended over human habits, which only recordings and reports reveal.

## 7. Scores and release thresholds

Two numbers per rule, because they answer different questions.

- **State rate**: failing states over states. Good for finding and fixing.
- **Clean-session rate**: sessions in which the rule never failed. This is the one a person
  feels: "how often do I get through a solve without the tool being wrong at me".

Failures are grouped by (surface, rule, construct, action), each group with one minimized
session. Counts ratchet down; a new failure needs a ledger row.

| Rule | Release threshold **[default]** |
|---|---|
| Error away from the cursor in an on-track state | 0 states |
| Panic; answer differs from a fresh tool at convergence | 0 |
| Error still shown after a finished line, on track | 0 states |
| A seeded mistake not reported, or not first | under 1% of off-track sessions |
| Offered fix does not produce the intended text | under 2% |
| Next token not offered in top 5 | under 2% of states |
| Enter lands in the wrong column | under 0.5% of Enters |
| Clean-session rate, all rules together | 95% |
| Coverage of cells | 100% of allowed cells, or the empty ones named and accepted |

## 8. Fidelity: one session, three ways to run it

| Level | Runs against | Sees | Volume |
|---|---|---|---|
| Core | the compiler's editor interface, in process | every answer | all states, every commit on a seeded sample, everything nightly |
| Protocol | the language server, over its wire protocol | ordering, cancellation, stale replies | a sample |
| Editor | the real editor in a browser | debounce, rendering, focus, what is actually on screen | a small sample, before a release |

The same session file and the same right answers at all three. A hand-written key-sequence
test is just a session someone wrote instead of generated, so that checker and this one
share a format and a runner.

## 9. Life of a failure, life of a report

A failure is minimized twice (shortest path, smallest program), saved as a named session,
and stays forever as a regression.

A report from Ryan goes: report, session file, which cell was it in? If the cell had states
and all passed, a rule is missing. If the cell was empty, a generator is missing. Either
way the fix is to the checker first, so the whole class fails, and to the tool second.

## 10. What this checker cannot tell us

- Whether a message is **well worded**. It knows an error should be there, and where. The
  rubric and the cold-reader checker judge wording.
- Whether completion is **useful** in a badly broken spot where the clean program gives no
  reference. That needs hand-written cases with a person's judgement of the right list.
- Habits no recording or report has shown.
- Whether the idiom bar is right. That is Ryan's judgement, sampled.
- How a human actually perceives timing; simulated pauses are a model.

## 11. Decisions for Ryan

| # | Decision | Default to work on |
|---|---|---|
| 1 | What shows on the line being typed | decided: the wrong/absent tag and cursor rule of 3.1; nothing on the token being typed until a 250 ms pause or leaving the line |
| 2 | May sessions be recorded, locally, from Ryan's own solves | no recording until Ryan says yes |
| 3 | Will Ryan grade 30 solutions to set the idiom bar | population = current pool, labelled unproven |
| 4 | The thresholds in section 7 | as written |

## 12. Build order

1. Session format, the core runner, linear and insert-into-chain paths, the error rules of
   3.1 for on-track states. First score.
2. Wrong-turn sessions from the shared catalogue. Off-track and recovered rules.
3. The coverage report. Generators for empty cells.
4. Completion, signature and indentation rules on the same sessions.
5. Protocol and editor fidelity levels.
6. Recording, once decision 2 is made; recalibrate the typing model against it.

## 13. Building it

Read [README.md](README.md) "Rules for whoever builds these" first. Everything below is
proposed unless it says "exists".

### 13.1 Where things go

| Thing | Path | Exists |
|---|---|---|
| Generator, runner, rules | `crates/cpl-cases-bin/tests/sessions.rs`, helpers in `crates/cpl-cases-bin/tests/sessions/` | no |
| Shared mistake catalogue | `crates/cpl-cases-bin/tests/mutants/mod.rs` (syntax slips, exists); the habit programs (exist) | partly |
| Saved sessions (regressions, reports) | `tests/sessions/<name>.session` | no |
| Report | `target/sessions.txt` | no |
| Counts | `tests/metrics.toml`, keys `session.<rule>` and `session.cells-empty` | no |
| Check and requirement | `plan/next/checks.toml` id `session.rules`, `plan/next/requirements.toml` id `editor.session-right` | no |
| The older replay test | `crates/cpl-cases-bin/tests/editor_replay.rs` (completion, signature, rename; 12 solutions, 80 sites) | exists, editor lane |

The tool is driven in process through `cpl_api::Workspace`
(`crates/cpl-api/src/workspace.rs`). The calls needed, all existing:

```rust
let mut ws = Workspace::closed_warm();          // one per session, reused across states
ws.apply(vec![Change::SetText { file: file.clone(), text: buffer.into() }]);
let snap = ws.snapshot();
let api = snap.file(&file).unwrap();
api.diagnostics(Depth::Full)   // errors
api.complete(at)               // completion list
api.signature_at(at)           // signature help
api.hover(at)                  // hover
api.highlights()               // highlighting
```

`crates/cpl-cases-bin/tests/diag_rules.rs` (`fn shown`) is a working example of the first
four lines. Reuse one `Workspace` across the states of a session: that is what an editor
does, and it is what makes the convergence law mean something.

### 13.2 The session file

Generated sessions are not stored; they are named by what made them and rebuilt on demand.
Only regressions and reports are saved. One format for both:

```text
# tests/sessions/chain-insert-second-dot.session
from: report r/cSQUr8XWhQ
final: crates/cpl-cases-bin/tests/seeded/chain-range.cp
start: final                      # or: empty
mistake: chain-range/second-dot
path:
  move 9:20                       # before the dot in inverse().adjacent, 1-based
  type "."
  expect errors <= 1              # an oracle line: checked in the state just reached
  key Backspace                   # the suffix was never deleted
  expect errors == 0
```

Actions: `type "text"`, `key Enter|Backspace|Tab|Escape`, `move L:C`, `select L:C-L:C`,
`paste "text"`, `accept "label"` (take that completion entry), `undo`, `redo`, `fix CODE`
(apply the first fix of that error). `expect` lines are optional; the laws and the rules of
section 3 are checked in every state without being written.

A generated session's name is `program-hash/order/revision/mistake/seed`. The runner must
be able to print any generated session in this format, so a failure can be saved with one
command and read by a person.

### 13.3 The state classifier

Each state needs the coverage axes of section 6. Compute them from the **final** program's
tree, not from the broken buffer: map the cursor's byte offset to the position in the final
text it is heading for, and read the enclosing `NodeKind` chain there. For a wrong-turn
state, use the tree of the intended program. Never classify from the damaged parse; its
shape is what is under test.

### 13.4 Work items, in order

Each is one or more commits, each green, landed with `cargo xtask land`.

**S1. States from a linear path.** Take a program; emit the buffer after each token typed
top to bottom (the pilot did this), with the cursor, the current line, and whether the line
is finished.
*Done when:* for every sampled program the last state equals the program byte for byte,
and a unit test shows the states of a three-line program exactly.

**S2. The two laws.** Convergence: at the last state, diagnostics, hover at every
identifier, and highlights equal those of a fresh `Workspace` on the same text. No panic
in any state (`std::panic::catch_unwind` per state, count and continue).
*Done when:* both run over 12 programs in under 60 s, and a deliberately stale answer
injected in a test is caught.

**S3. Error rules for on-track states.** From section 3.1: (a) no error whose span is
outside the construct the cursor is in; (b) after a finished line with nothing open, no
error; (c) no more than one error on the cursor line. Report per rule: state rate,
clean-session rate, groups by (code, construct).
*Done when:* the numbers are in `tests/metrics.toml`; the pilot's figures are roughly
reproduced (183 away-from-cursor states, 57 of 259 finished lines with errors, over 12
programs) or the difference is explained in the commit.

**S4. The wrong/absent tag.** `cpl_diag::registry::cause` defaults every code to
`Wrong`. `Absent` covers missing string terminators, closing delimiters,
blocks and match arms. Check all emission sites before adding a code,
not just the registry trigger: an expected-expression diagnostic can also
flag a doubled operator or a bare `if` as an operand. Never delay those.
Still to build: the editor holds back an absent error while inside the block its
span is in. This changes the tool: coordinate with the editor lane before touching
`crates/cpl-api`, and rerun cursor cases and protocol tests.
*Done when:* rule (a) of S3 drops, and a new rule "a wrong-tagged error present in the full
check is shown in every state" stays at 0.

**S5. Wrong-turn sessions.** For each catalogue entry and each place it applies: type the
program with the mistake, continue typing past it, then repair it. Rules: the mistake's
error is present from the state after it is made; it is first; its span touches the
changed token; it is the only error that the clean session lacks; after repair it is gone
and nothing is new.
*Done when:* the seeded tables in `diag_rules.rs` (match comma, chain range) are
reproduced as sessions and fail the same way.

**S6. Revision paths.** Start from the final program with one piece removed, retype the
piece in place: a chain step, a call argument, a match arm, a parameter, a field, a wrap
in a call. This is where `a.b().|.c()` lives.
*Done when:* each revision kind has at least 200 states and its own row in the report.

**S7. Coverage report.** Classify every state (13.3), print cells with fewer than k states
by name, and the share covered.
*Done when:* `session.cells-empty` is a ratcheted number and the report lists the ten
emptiest constructs.

**S8. Damaged backgrounds and no-intent sessions** (4.5, 4.6). Non-interference is the
oracle: answers at identifiers that do not depend on the damaged item equal the clean
run's. "Depends on" is what `recover.stable-cross-item` already defines
(`plan/next/design/editor/testing.md` 1a); reuse its code in
`crates/cpl-cases-bin/tests/recovery_mutants.rs`.
*Done when:* both families run and the edge list of `testing.md` section 4 is applied to
every sampled program.

**S9. Other surfaces.** The editor lane moves the completion and signature rules of
`editor_replay.rs` onto these states. Enter and indentation need the key model of
[keys.md](keys.md).

**S10. Protocol and editor levels** (section 8), sharing the runners of [keys.md](keys.md).

### 13.5 Traps

- **Token prefixes are not keystrokes.** A state in the middle of an identifier is a
  different cell from one between tokens. S1 may start at token granularity, but the
  report must say so, and character granularity is needed before completion rules mean
  anything.
- **Auto-closed brackets.** A real editor inserts `)` when `(` is typed. A path that never
  does this tests states no user sees. Model it from S6 on: typing an opener inserts the
  closer after the cursor; typing the closer steps over it.
- **Do not count one cause many times.** One unfinished function can produce the same false
  error in 300 consecutive states. Report states, and also distinct (program, construct,
  code) triples; fix by the second number.
- **Sampling must be by hash, not by order.** The first 12 programs in path order are all
  from one contest source. Pick by a hash of the path and a fixed seed, as
  `mutants::sample` does.
- **Time.** The pilot ran 3318 states in well under a minute with one warm workspace per
  program in parallel threads (`per_solution` in `editor_replay.rs` shows the pattern). A
  cold workspace per state is hundreds of times slower.
- **The 250 ms pause is an editor behaviour, not an api behaviour.** At the core level
  there is no clock. Model "paused" and "left the line" as explicit actions in the path.
- **A failing rule is not always a tool bug.** If a rule faults a state a person would
  call fine, the rule or the definition of "working here" is wrong. Change the document
  first and say so in the commit.

### 13.6 What to ask Ryan

Only the decisions of section 11, and any case where the right answer in a state is a
matter of taste (for example, whether a half-typed `match` with no arms yet should show a
marker). Bring the state, what is shown today, and two options.

## Appendix: evidence and existing pieces

**Pilot** (*measured*, throwaway code): 12 solutions typed linearly token by token, 3318
on-track states. 183 showed an error away from the cursor (E0409, E0302, E0314, E0608).
424 showed several errors on the cursor line. 57 of 259 finished lines still showed errors.
No panic. These are candidate failures, not proof that each error is wrong.

**Existing pieces and their fate under this design.** A completion and signature replay
(12 solutions, 80 cut points): becomes rules 3.2 and 3.3 on shared sessions. A prefix
family in the recovery tests: becomes the linear order. The mutation kinds and habit
programs: become the slip and habit classes of the catalogue. An unbuilt "edit replay"
design in the editor testing doc: superseded by sections 4 and 8. The written rule that the
token being typed is exempt until a 250 ms pause: adopted as decision 1's default.
