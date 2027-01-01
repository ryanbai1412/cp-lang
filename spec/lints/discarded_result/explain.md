A bare expression and `let _ =` both discard the result. Use the value, or change the function to return nothing if callers only need its side effects.

Mark a function `@droppable` when callers can safely ignore its result. To discard a value at one call site, put the call inside `with lint(discarded_result: allow):`.
