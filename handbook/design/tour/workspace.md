# What happens when you edit

An editor asks the CP Lang compiler for types and errors after each
edit. Imagine pressing Enter above the first line of this program.

```text
fn twice(x: Int) -> Int = x + x

let xs = [2, 5, 8]
print(twice(xs[1]))
```

`twice` adds its integer argument to itself. List keys start at zero,
so the program reads 5 and prints 10. Inserting the blank line changes
every later line number. The meaning of the addition stays the same.
CP Lang tracks the difference so it can move a diagnostic (a message
attached to a source location) without repeating all the work that
produced it.

## A workspace changes, a snapshot answers

A *workspace* owns the set of open files and a compiler database.
Applying a batch of edits advances its revision. A *snapshot* is the
view a tool uses to ask questions about one revision. A revision is a
number identifying one batch of file replacements or removals. The
database here is an in-memory store of compiler answers.

In the Rust interface, `&mut self` means the operation can change the
workspace. `&self` means the caller only needs shared access. The arrow
introduces the return type.

```rust
// Workspace
pub fn apply(&mut self, changes: Vec<Change>) -> Revision
pub fn snapshot(&self) -> Snapshot

// Snapshot
pub fn file(&self, file: &FileId) -> Option<FileApi<'_>>
pub fn program(&self, root: &FileId) -> Answer<Result<ProgramApi, Vec<Diagnostic>>>
```

`apply` accepts a list of changes. `snapshot` captures the resulting
view. `file` looks up a file by identity and gives access to operations
like hover. `Option` allows for a file that has already been closed.
`program` starts at a root file and tries to build a runnable program.

Read its return type from the outside in. `Answer` accounts for
cancellation. The inner `Result` tells you whether the source built.
A user typing a new character can make a request obsolete. That should
never produce an error squiggle. A completed request returns either
`ProgramApi`, a handle for running the program, or a list of diagnostics
explaining why it could not be built.

The snapshot shares the database. A reader temporarily holds the inputs
steady while it works. Applying changes can cancel older work.
An editor also checks document versions before displaying results.

A disk workspace finds project libraries through the filesystem. A
closed workspace sees supplied files and embedded library text. This lets
the browser analyze code without access to the user's project directory.

## A compiler made of questions

A *query* is a computation with a name, a key and an answer. The key
selects which question to answer. For example, the parse query takes a
file ID. The body query identifies a function and the context in which
to check it. The driver connects the stages. It asks `Db::get` for a
result. The database calls the query's `compute` method when it needs
to calculate one. In the signatures, `Q` stands for a particular kind
of question and `Q::Key` is the input type that question accepts.

```rust
// Db
pub fn get<Q: Query>(&self, key: &Q::Key) -> Answer<Q>

// Query
fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError>
```

Two Rust libraries use the name `Answer`. Inside `cpl-db`
the type parameter identifies a query and its associated result. At
the public API the type parameter is the value the tool asked for.

When one computation asks for another, the database records the read.
It saves the result and the reads together as a *memo*. The actual reads
form a graph. An edge means “my answer depends on yours.”

```text
check the call twice(xs[1])
    needs the signature of twice
    needs the type of xs
    needs the indexing implementation

check the body of twice
    needs the declaration of x
    needs the meaning of + on Int
```

These are conceptual dependencies. The driver also has queries for
declaration tables, top-level statements, inferred results and other
shared facts.

## What survives the next keystroke?

The database remembers two moments for an answer. When did it last check
that the answer was current? When did the answer last *change*?

Suppose you insert a blank line. The parser reads the new file. A
downstream query compares the function's content with the old version.
If the content is equal, dependents can stay current. This is **early
cutoff**. The parser still does work.

Now replace `x + x` with `x + x + 1`. The output becomes 11. The
body and its executable form must change.
Callers that read only the same declared signature can retain their
typing answers. If you change the parameter type, callers need to check
their arguments again. An inferred result can also create a dependency
on a fact computed from the body.

This explains a common source of slow edits. A query asking for one
method can accidentally depend on a whole module. A small query that
returns just that method gives the database a useful point to compare
old and new answers.

## When questions depend on each other

Consider two functions that call each other. Some functions inherit
runtime checks from their caller, such as checking that a key is in
bounds. Asking which checks each
can use may lead back to the original question. For queries whose
answers can only grow, the author can supply an initial answer called
`bottom`. The database starts there and repeats the computations until
the answers stop changing. This stable result is a *fixed point*.
For example, suppose A calls B and B calls A. Only B checks a list
key directly. Starting from empty sets of checks, B discovers the key
check. A inherits it through its call to B. A subsequent round adds
nothing. Both answers now say that changing the caller's check settings
could affect a key check. Queries without cycle support report an error.

The database tracks in-flight work so parallel readers can share a
computation. A separate mechanism exports selected stable answers to
disk. The CLI can load standard-library declarations on a later run after
validating the build and inputs. Removing a file lets the database
discard work tied to it. Restarting a tool loses its in-memory answers.
Only the answers saved in a compatible cache can cross that boundary.

To test an edit, compare the result with a fresh workspace opened on
the final text. Then count how many bodies the edited workspace checked
again. The first comparison catches stale answers. The count catches
unnecessary work. A long session needs one more measurement, how much
of each obsolete version the database still holds.

# Reference

- [Workspace and snapshots](../../../crates/cpl-api/src/workspace.rs) own revisions, source files, cancellation and file-level answers.
- [Query database](../../../crates/cpl-db/src/db.rs) implements lookup and verification. [Cycles](../../../crates/cpl-db/src/db/cycle.rs) and [settling](../../../crates/cpl-db/src/db/settle.rs) handle recursion.
- [Check reachability](../../../crates/cpl-driver/src/linked/reach.rs) is a concrete growing query. [Module reads](../../../crates/cpl-driver/src/db_items/module_read.rs) show how a broad answer becomes a narrow dependency.
- [CLI cache](../../../crates/cpl-cli/src/cache.rs) handles files. [Library artifacts](../../../crates/cpl-driver/src/front/std_artifact.rs) select and validate the answers.
- [Edit tests](../../../crates/cpl-driver/src/tests/early_cutoff.rs) count recomputations. [Workspace tests](../../../crates/cpl-api/src/workspace/tests.rs) cover cancellation and file removal.

[All chapters](../overview.md) · [Next · How text acquires meaning](checking.md)
