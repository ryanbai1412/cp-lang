# How a binding gets its value

Draft for Ryan, 2027-01-01. A from-scratch design, written without regard
to what main does today. It would replace section 6 of RFC 0005 and extend
the table in R05.3.6. Nothing here is built.

## The problem

A name can be introduced by `let`, `var`, a `match` arm, `if let` or a
tuple pattern. Each needs an answer to one question: does the
name borrow the value, own it, or stand for the place it lives in? If the
forms answer differently, or the compiler answers by copying, programs get
slow in ways the source doesn't show.

## Goals

1. No binding form ever deep-copies. The only copy is a written `.clone()`.
2. One rule for every form, so `match e: Some(x)` and `let x = e!` mean the
   same thing.
3. A reader can tell from the source whether a binding can change its
   source.
4. The obvious program compiles. An error is for a real conflict, and says
   which two lines conflict.

## The rule

**A pattern names parts of a value. Each name is bound as if by `let` to
that part.** So there is only one case to define: what `let x = src` binds.

| `src` is | `x` is | Cost |
|---|---|---|
| a plain value (`Int`, a tuple of ints) | a copy of the bits | none |
| a fresh value: `make()`, `[1, 2]`, `xs.clone()` | the owner | none |
| a heap place: `b`, `b.f`, `b[i]`, a payload of `b` | a **read lend** of that place | none |
| `mut place` | a **mut lend**: `x` is another name for the place | none |

One more rule turns a lend into ownership without new syntax:

**A lend whose owner is finished becomes the owner.** If `x` borrows a
place inside an owned variable `b`, and `b`'s current value is never read
again after the binding (`b` goes out of scope, or is assigned a new value
first), then `x` owns what it names. It can be stored, returned, pushed or
written. This is a move, decided by the same last-use analysis that already
ends lends.

That gives three outcomes, all free:

| You write | What happens |
|---|---|
| read the binding | borrow |
| store or keep the binding, and the source is finished | move |
| store or keep the binding, and the source is used again | error: "`s` borrows `e`, which is used on line N; write `s.clone()`" |
| write through the binding | needs `mut` on the source (below) |

## Examples

**Read.** Borrows, whatever `e` is.

```python
match e:
    Ask(s, k) => print(s, k)
    Stop => print("stop")
```

**Keep, source finished.** `s` takes the string. No copy.

```python
match make():                 # fresh value
    Ask(s, _) => log.push(s)

var e = make()
match e:                      # e is never read again
    Ask(s, _) => log.push(s)

match e:
    Ask(s, k) =>
        e = Ev.Ask("zz", 9)   # e gets a new value before any other read
        print(s, k)           # s owns the old string
```

**Keep, source still used.** Error, with the fix in the message.

```python
match e:
    Ask(s, _) => log.push(s)  # error: s borrows e, which is read below
print(e)
```

**Write in place.** The source is lent `mut`, as it is everywhere else in
the language (`f(mut a)`, `let p = mut a[i]`).

```python
var entry = map.get_entry()
match mut entry:
    Some(k) => k += 1         # writes entry's payload
    None => print("none")
```

The same spelling works for `if let k = mut entry:` and
`let (a, b) = mut pair`. Loops keep their own rules (chapter 6); I have
not redesigned them here.

## `let` and `var`

`let` and `var` only say whether the name can later be bound to something
else. What the name holds comes from the right side.

| Right side | `let a = …` | `var a = …` |
|---|---|---|
| owned or plain value | `a` is fixed | `a = x` replaces the value |
| read lend (`b[i]`) | fixed, read-only | `a = b[j]` points `a` at another part; still read-only |
| mut lend (`mut b[i]`) | `a = 10` writes `b[i]`; `a` always names `b[i]` | rejected |

A mut lend is a fixed second name for a place, so it is bound only by
`let`, and `a = …` on it always writes the place. With `var` the same
statement could mean "write `b[i]`" or "make `a` hold something else", so
it is an error. This is not new: it is decision 757 and R05.3.7, and main
implements it (checked 2027-01-01: the `let` form prints `1 10 3`, the
`var` form is E0403). A cursor that moves is an index, bound afresh each
turn (`let node = mut nodes[i]`); the language has no pointers
(handbook/language/ownership.md).

A pattern under `match mut` or `if let … = mut` binds its names as `let`.

## Why `mut` is written and not inferred

The alternative is to make a pattern name writable whenever the scrutinee
is a `var`, so `match entry: Some(k) => k += 1` works as typed. I recommend
against it, for one concrete reason: plain payloads.

```python
match entry:
    Some(k) =>
        k += 1          # scratch arithmetic, or a write to entry?
        use(k)
```

With inference this silently changes `entry`. A contestant who wanted a
scratch value has a wrong answer and no diagnostic. Swift made the opposite
choice (`case .some(var k)` changes a copy) and that is a well-known source
of bugs in the other direction. Writing `mut` removes the ambiguity:

- without `mut`, `k += 1` is an error whose message is "write `match mut
  entry` to change `entry`, or `var k2 = k` for a scratch copy";
- with `mut`, a reader sees at the top of the `match` that the arms change
  `entry`.

The cost is four keystrokes, paid only when writing through a pattern, and
the compiler tells you when.

## How this differs from the current spec

| Case | Current R05.3.6 | This design |
|---|---|---|
| `let s = t.name` | read lend | same |
| `match` / `if let` payload | not stated; the compiler copies when the scrutinee is a local | read lend, like any part |
| keeping a part whose owner is finished | error, or a hidden copy | move |
| writing through a pattern | impossible (`entry!.f()` is the workaround) | `match mut`, `if let .. = mut` |
| `let ys = b`, `b` an owned heap local | `b` always moves | read lend by default, move on last use |

### Last use of an owned local

Ryan's suggestion on 2027-01-01 is the working proposal for R4.
At `let ys = b`, move when every continuation is finished with this
value of `b` and no outstanding loan prevents the transfer. Otherwise
`ys` reads from `b`. The same test applies to `var`. Plain values copy
their bits. A read parameter still belongs to the caller.

An assignment to `b` ends the old value after the right side runs.
Count uses in the next loop iteration, uses through live aliases and
uses in any reachable branch. Decide at the binding. A later last
read of `b` does not retroactively turn `ys` into an owner.

```python
let ys = b
rows.push(ys)
print(b)
```

Adding the last line changes whether the push is legal. Diagnose the
push, point to the later read of `b`, and offer `rows.push(ys.clone())`.
If the push is replaced by `print(ys)`, both reads should work. Test
those edits, a loop back edge, an outstanding slice, a conditional
read and replacement of the old value before changing R05.3.6.

## What the compiler needs

The analysis needs both live sources and last reads. It records the
transfer in the IR at the binding so lowering and both backends agree.
R4 must specify which parts can be moved out safely and how to release
the remaining parts exactly once.

## Conformance changes if accepted

- The three `match-payload-*` cases that assert a copy: two become "ok,
  zero copies" (the payload moves), and the one that replaces a global from
  another fn becomes E0602.
- New cases: payload read, payload moved from a fresh value, from a dead
  variable and from a replaced variable; payload kept while the source is
  used (error); `match mut` and `if let = mut` writing in place; a plain payload written without `mut` (error with both fixes).
- Decision 458's copy limit drops by the copies these cases no longer make.
