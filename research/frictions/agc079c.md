# agc079c — Reversible Queue Sort

The stack reads `opp_below` from the removed run via `runs.pop()!`. A hit from `runs.last` borrows the stack until its last use.

## Resolved with `std.deque.LinkedList`

The dream now uses `splice_back` directly. The nested helper updates the caller's run in place, including the link to the next run.

```cp
fn swallow(mut l: Run):
    var under = runs.pop()!
    l.vals.splice_back(mut under.vals)
    l.opp_below = under.opp_below
```

The port still implements the links with parallel predecessor and successor arrays.
