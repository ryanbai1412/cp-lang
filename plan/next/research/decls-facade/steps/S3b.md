# S3b. Recursive struct fields

The collector repeats field conversion until counts stop changing.
`StructSetsOf` already starts at zero. Both compute n = 1 + n for
`struct Node(children: List<Node>, f: Int -> Int)`. Checking the
declaration alone timed out after 15 seconds. Omitting f took 4.22 s.
R03.2.9 permits the list. An iteration limit would leave recursive
references with the wrong number of sets.

1. Record each reference to a struct in field conversion, including
   through aliases, and count directly written function types. Preserve
   multiple occurrences. Use the same conversion in the collector and
   in a query per struct in front/answers/structs.rs.
2. Solve the finite reachability problem by strongly connected
   components. Every member of a cycle has the same set vector. Assign
   disjoint slots to its written callbacks and to each outgoing use.
   Inside the cycle, pass that vector through unchanged. For a singleton
   without a self edge this gives the old field order and multiplicity.
3. Remove both numeric iterations. Compare the query with collected
   rows in front_equal. Check zero, one and several callbacks, mutual
   recursion through lists, aliases, and two fields of one holder type.
   Verify edits which create and break a cycle. Exercise a callback call
   in the interpreter and C++. Run the S3a gates. A missing callback,
   changed acyclic slot or repeated slot on separate fields fails the step.

## Results

The collector and query share one iterative component walk with the
inferred-result cycle check. Field collection only needs a named row's
arity, so it can run before converting defaults. The driver test checks
a type alias, omitted defaults, two independent uses around a callback,
an empty cycle and a mutual cycle broken and restored in the same db.
All 91 focused driver and 24 checker and items tests passed. The
recursive-callback case printed 7 and 10 across the interpreter, engine,
canonical IR and C++. Arch, clippy and work passed.
