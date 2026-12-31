# What happens when you edit

Imagine pressing Enter above `twice`. Every later line number changes.
The meaning of the addition stays the same. CP Lang keeps track of the
difference so it can move a diagnostic without repeating all the work
that produced it.

## A workspace changes, a snapshot answers

A *workspace* owns the set of open files and a compiler database.
Applying a batch of edits advances its revision. A *snapshot* is the
view a tool uses to ask questions about one revision.

```rust
// Workspace
pub fn apply(&mut self, changes: Vec<Change>) -> Revision
pub fn snapshot(&self) -> Snapshot

// Snapshot
pub fn file(&self, file: &FileId) -> Option<FileApi<'_>>
pub fn program(&self, root: &FileId) -> Answer<Result<ProgramApi, Vec<Diagnostic>>>
```

Read the last return type from the outside in. `Answer` accounts for
cancellation. The inner `Result` tells you whether the source built.
A user typing a new character can make a request obsolete. That should
never produce an error squiggle.

The snapshot shares the database. A reader acquires a lease so the inputs
stay consistent while it works. Applying changes can cancel older work.
An editor also checks document versions before displaying results.

A disk workspace finds project libraries through the filesystem. A
closed workspace sees supplied files and embedded library text. This lets
the browser analyze code without access to the user's project directory.

## A compiler made of questions

A *query* is a computation with a name, a key and an answer. The key
selects which question to answer. For example, the parse query takes a
file ID. The body query identifies a function and the context in which
to check it.

```rust
// Db
pub fn get<Q: Query>(&self, key: &Q::Key) -> Answer<Q>

// Query
fn compute(db: &Computing<Self>, key: &Self::Key) -> Result<Self::Value, DbError>
```

The two crates use `Answer` for different boundaries. Inside `cpl-db`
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

Now change the addition. The body and its executable form must change.
Callers that read only the same declared signature can retain their
typing answers. If you change the parameter type, callers need to check
their arguments again. An inferred result can also create a dependency
on a fact computed from the body.

This explains a common source of slow edits. A query asking for one
method can accidentally depend on a whole module. A small query that
returns just that method gives the database a useful point to compare
old and new answers.

## When questions depend on each other

Consider two functions that call each other. Asking which checks each
can use may lead back to the original question. For queries whose
answers can only grow, the author can supply an initial answer called
`bottom`. The database starts there and repeats the computations until
the answers stop changing. This stable result is a *fixed point*.
Other cycles produce errors.

The database tracks in-flight work so parallel readers can share a
computation. A separate mechanism exports selected stable answers to
disk. The CLI can load standard-library declarations on a later run after
validating the build and inputs. Editing a user file, closing it and
starting a different compiler process exercise three different kinds of
reuse.

# Reference

- [Workspace and snapshots](../../../crates/cpl-api/src/workspace.rs) own revisions, source files, cancellation and file-level answers.
- [Query database](../../../crates/cpl-db/src/db.rs) implements lookup and verification. [Cycles](../../../crates/cpl-db/src/db/cycle.rs) and [settling](../../../crates/cpl-db/src/db/settle.rs) handle recursion.
- [Check reachability](../../../crates/cpl-driver/src/linked/reach.rs) is a concrete growing query. [Module reads](../../../crates/cpl-driver/src/db_items/module_read.rs) show how a broad answer becomes a narrow dependency.
- [CLI cache](../../../crates/cpl-cli/src/cache.rs) handles files. [Library artifacts](../../../crates/cpl-driver/src/front/std_artifact.rs) select and validate the answers.
- [Edit tests](../../../crates/cpl-driver/src/tests/early_cutoff.rs) count recomputations. [Workspace tests](../../../crates/cpl-api/src/workspace/tests.rs) cover cancellation and file removal.

[Next · How text acquires meaning](checking.md)
