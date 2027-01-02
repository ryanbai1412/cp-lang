# The rubric: design

> Drafts: `tests/quality/cards.tsv`. Each kind has exactly one family, with
> positive and negative criteria and references to mechanical checks. References
> are not proof of the qualitative criteria. Human decisions and reasons live in
> `tests/quality/reviews.tsv`, joined to examples by exact ID and fingerprint
> ([review procedure](snapshots.md)). Empty review history means no approved
> examples. Sections below describe the target, including editor cards.

## 1. The claim this document set exists to make

> For every kind of thing in the language, and every kind of mistake, it is written down
> what a good error, hover and completion entry says, with examples Ryan approved and
> examples he rejected.

The other four checkers are only as good as their definition of "right". Where that
definition is a matter of judgement, it lives here. Without it, a cell of the grid is
**undesigned**: nothing can fail, and the gap is found by using the editor. Reuse the
existing worked examples (including domain hover, example 7) as drafts, not verdicts.

## 2. What already exists, and what is missing

| Exists | Where | Gives |
|---|---|---|
| Rules for any error | `handbook/guidelines/errors-checklist.md`, R1 to R18 | what every error owes: where it points, what it says, the fix |
| The error card | `handbook/design/ux/editor-diagnostics.md`, "Anatomy", "Worked examples" | the layout and about a dozen examples |
| The hover card | `handbook/design/ux/editor-hover.md`, "Anatomy of the card", "Worked examples" | the layout and examples |
| Completion and signature | `handbook/design/ux/editor-completion.md`, `editor-signature.md` | the same for those surfaces |

These are general. What is missing is the layer between "every error has a fix" and one
specific message:

1. **A card per kind.** What a good answer contains for *this kind of feature* (a domain,
   a trait, a generic function, a pipeline value) or *this kind of mistake* (an optional
   used as a value, a wrong callback shape). The general anatomy does not say what goes in
   the slots for a domain.
2. **Verdicts.** Examples marked approved or rejected **by Ryan**, each with his reason.
   The existing worked examples were written by agents as targets and have not been
   marked.
3. **The link to rules.** Which statements of a card are countable, and the output-checker
   rule that enforces each.

## 3. A card

One card per (kind, surface). Short: it must fit on a screen.

```text
# rubric/errors/optional-used-as-value.md

kind: mistake / optional used as a value
surface: error
applies to: any expression of type ?T used where T is needed
            (catalogue entry: optional-used-as-value)

## Must contain
1. Which expression is optional, by its source text.               [countable: O-name-the-expr]
2. Why: what makes it optional (the call that can find nothing).   [judgement]
3. The ways to handle it, as code the user can paste,
   at most three, the common one first.                            [countable: O-fix-count]
4. The span on the optional expression, not on the operator.       [countable: gate on-the-mistake]

## Must not
- Suggest a cast.                                                  [countable: O-no-cast-advice]
- Print the type with an unknown part.                             [countable: shows-error-type]

## Approved
<snapshot id>   <reviewer, date, exact reason; do not populate before review>
## Rejected
<snapshot id>   <reviewer, date, exact reason and link to the specific case>
## Open
- Should the message name the function's doc ("first_ge returns None when ...")?
```

| Part | Rule |
|---|---|
| `kind`, `surface`, `applies to` | identify the grid cells this card designs; `applies to` names the catalogue entry or the feature kind and roles |
| Must contain / Must not | numbered statements, each tagged `countable` with the rule id that enforces it, or `judgement` |
| Approved / Rejected | snapshot ids from [snapshots.md](snapshots.md) with the verdict, who, when, and the reason in the reviewer's words |
| Open | questions for Ryan |

A cell is **designed** when a card applies to it and the card has at least one approved
example. That is the definition the grid in [README.md](README.md) uses.

## 4. Which cards are needed

The list is generated, not chosen: it is the set of kinds in the shared inventory and
catalogue.

**Error cards: one per mistake entry** of the catalogue, grouped into families so related
cards share wording:

| Family | Entries (from Ryan's feedback) |
|---|---|
| Wrong operation on a value | field called, method not called, index a non-indexable, `.adjacent` not callable |
| Optionals | optional used as value, unwrap of a non-optional, `abs(?x)`, what a search returns |
| Callbacks | wrong arity, wrong return, `sort(by:)` with a comparator |
| Inference | cannot infer, what to annotate, a later use that cannot be typed (`min=` with `None`) |
| Domains and indices | index in the wrong space, `Subset<k>` needing a domain, domain versus type |
| Traits | does not implement, what would satisfy it, "does not implement Seq" after collect |
| Names | unknown name, guessed method, not imported |
| Syntax | each recovery kind: missing colon, stray comma in a match arm, second dot in a chain, inline `if` needing parentheses |
| Missing warnings | read before set, hidden cost |
| Runtime | each trap kind |

**Hover cards: one per kind of declaration by role.** Local, parameter, field, function,
method, generic function, lambda, type, alias, domain, domain value, trait, impl, enum
variant, module, keyword, operator, literal, and "a value in the middle of a chain". The
last one is where the long-iterator complaint lives: its card must say what the element
is before the full type.

**Completion and signature cards: one per kind of entry.**

## 5. How a card gets written and approved

1. The lane drafts cards for one family, from the existing anatomy documents and Ryan's
   feedback pages.
2. Snapshots for the family's cells are generated ([snapshots.md](snapshots.md)).
3. Ryan reviews the batch: the draft cards and one representative snapshot per cell. He
   edits "Must contain", marks examples, answers the open questions.
4. Countable statements become rules in the output checker, each citing the card. They
   then judge every case in the cell.
5. The card is the definition from then on. A later complaint either breaks a statement
   (a bug), or shows the card is wrong (edit the card first).

Ryan's time is the scarce input. A batch is one family, under 15 minutes to review.

## 6. Scores

| Number | Release **[default]** |
|---|---|
| Kinds with a card | 100% |
| Cards with at least one approved example | 100% |
| Statements tagged countable that have a rule | 100% |
| Statements tagged judgement | reported; each card's are re-read when its family's snapshots change |
| Ryan's feedback items mapped to a card statement or to `plan/QUESTIONS.md` | 100% |

## 7. What it cannot tell us

A card says what good looks like to Ryan. It is not evidence that other users agree.

## 8. Building it

Read [README.md](README.md) "Rules for whoever builds these" first.

### 8.1 Where things go

| Thing | Path | Exists |
|---|---|---|
| Cards | `handbook/design/ux/rubric/<surface>/<kind>.md` | no |
| Index: every kind, its card or "none", approved count | generated into `handbook/design/ux/rubric/README.md` | no |
| The check that every countable statement cites a rule that exists | a row in `plan/next/checks.toml`, run by `cargo xtask arch` beside `req.linked` | no |
| Ryan's feedback | the Notion page "CP Lang" and its four feedback sub-pages (read through the Notion tools; screenshots are not readable by text tools, so say when a complaint may live only in an image) | yes |
| The deduplicated feedback list | the diagnostics lane's `todo.md` holds the mapping in progress; it is not committed, so ask the lane | partly |

### 8.2 Work items, in order

**R1. The feedback table.** Every feedback item, one row: quote, link, surface, kind
(catalogue entry or feature kind), and one of: card statement, language or std gap
(`plan/QUESTIONS.md`), not yet mapped. Commit it as
`handbook/design/ux/rubric/feedback.md`.
*Done when:* no row is "not yet mapped", or the unmapped ones are listed for Ryan.

**R2. One family end to end: optionals, errors.** Draft the cards, generate the
snapshots, send Ryan the batch, turn his countable statements into rules.
*Done when:* the cards have approved and rejected examples with his reasons, and the
rules have measured counts.

**R3. The index and its check.** Generate the list of kinds from the catalogue and the
inventory; fail when a kind has no card unless it is listed as undesigned with a date.
*Done when:* the designed score is a number in `tests/metrics.toml`.

**R4. The remaining error families,** largest snapshot failure counts first.

**R5. Hover cards** are drafted by the editor lane in the same format; the diagnostics
lane supplies the shared rule for how a type is shown (output checker family D), since
errors and hover must print types the same way.

### 8.3 Traps

- **Do not write the message in the card.** A card states what must be present, not the
  sentence. Wording is judged on snapshots.
- **Do not mark examples on Ryan's behalf.** Quote his feedback for rejections that he
  already made in writing, with the link. Anything else waits for his review.
- **"Countable" must be honest.** If a statement can be satisfied by filler ("has help
  text"), it is not countable as written. Tighten it or tag it judgement.
- **A card that needs the language to change is not a card.** "Say how to subtract an
  element from a `Subset`" has no good answer if the language cannot do it. Record the
  gap and write the card for the accurate message.
- **Keep it to a screen.** A card that needs scrolling will not be reviewed.

### 8.4 What to ask Ryan

Review batches, one family at a time. The open questions at the foot of each card.
