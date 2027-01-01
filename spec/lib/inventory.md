# Comparative inventory

Search for a familiar name to find the CP Lang equivalent (rule `std-api/R15`).
The left-hand names also work in search and completion. A prefix before
the colon identifies the type or module that declares the operation:
`List`: `a.push(x)` means that `a` is a list.

## C++ STL

| From | Operation | CP Lang |
|---|---|---|
| C++ | `sort`, `stable_sort` | `a.sort()` in place |
| C++ | `lower_bound` | `a.first_ge(x)` |
| C++ | `upper_bound` | `a.first_gt(x)` |
| C++ | `partition_point` | `std.seq`: `a.bsearch(ok, last: true)` for a true prefix followed by a false suffix |
| C++ | `next_permutation` | `a.next_permutation()` |
| C++ | `reverse` | `a.reverse()`, the view `a.rev` |
| C++ | `accumulate` | `Seq`: `a.sum()`, `a.fold(op)` |
| C++ | `partial_sum` | `a.scan(+)`, `prefix_fold(+, a)` |
| C++ | `unique` | `a.dedup()` |
| C++ | `min_element`, `max_element` | `std.seq`: `a.min()`, `a.max()` return optional entries; the key is the index |
| C++ | `count` | `Seq`: `a.count(v => v == x)` |
| C++ | `nth_element` | `a.select(k)` |
| C++ | `rotate` | `a.rotate_left(k)` |
| C++ | `swap` | `List`: `a.swap(i, j)` |
| C++ | `gcd`, `lcm` | `gcd(a, b)`, `lcm(a, b)` |
| C++ | `priority_queue` | `Heap` |
| C++ | `set` | `SortedSet` |
| C++ | `multiset` | `SortedBag` |
| C++ | `map` | `SortedMap` |
| C++ | `unordered_map`, `unordered_set` | `HashMap`, `HashSet` |
| C++ | `unordered_multiset` | `Counter` |
| C++ | `deque` | `Deque` |
| C++ | `bitset` | `Bitset` |
| C++ | `push_back`, `emplace_back` | `List`: `a.push(x)` |
| C++ | `pop_back` | `List`: `a.pop()` returns the last element or None |
| C++ | `size`, `length` | `Sized`: `a.len` |
| C++ | `empty` | `List`: `a.is_empty` |
| C++ | `front`, `back` | `a.first`, `a.last` |

## Python

| From | Operation | CP Lang |
|---|---|---|
| Python | `sorted` | `a.sorted()` |
| Python | `reversed` | `a.rev` |
| Python | `sum`, `any`, `all` | `Seq`: `a.sum()`, `a.any(p)`, `a.all(p)` |
| Python | `min`, `max` | `std.seq`: `a.min()`, `a.max()` return optional entries |
| Python | `enumerate` | `a.items` |
| Python | `defaultdict` | `HashMap` |
| Python | `zip` | `zip(a, b)` |
| Python | `pow(a, b, m)` | `pow_mod(a, b, m)` for nonnegative exponents |
| Python | `math.comb` | `choose(n, k)` |
| Python | `math.isqrt` | `isqrt(n)` |
| Python | `collections.Counter` | `xs.tally()`, `Counter` |
| Python | `collections.deque` | `Deque` |
| Python | `heapq` | `Heap` |
| Python | `bisect_left`, `bisect_right` | `a.first_ge(x)`, `a.first_gt(x)` |
| Python | `itertools.accumulate` | `a.scan(+)` |
| Python | `itertools.groupby` | `a.runs()` |
| Python | `itertools.permutations` | `a.permutations()` |
| Python | `itertools.combinations` | `a.combinations(k)` |
| Python | `itertools.product` | `product(a, b)` |
| Python | `itertools.chain` | `chain(a, b)` |
| Python | `itertools.takewhile`, `dropwhile` | `a.take_while(p)`, `a.drop_while(p)` |
| Python | `random.shuffle` | `shuffle(mut a)` |
| Python | `append` | `List`: `a.push(x)` |
| Python | `appendleft` | `Deque`: `d.push_front(x)` |
| Python | `popleft` | `Deque`: `d.pop_front()` returns the first element or None |

## Java

| From | Operation | CP Lang |
|---|---|---|
| Java | `ArrayList` | `List` |
| Java | `Arrays.sort`, `Collections.sort` | `a.sort()` |
| Java | `Collections.reverse` | `a.reverse()`, the view `a.rev` |
| Java | `Collections.shuffle` | `shuffle(mut a)` |
| Java | `Collections.swap` | `List`: `a.swap(i, j)` |
| Java | `TreeMap`, `TreeSet` | `SortedMap`, `SortedSet` |
| Java | `HashMap`, `HashSet` | `HashMap`, `HashSet` |
| Java | `LinkedHashMap` | `HashMap` has no iteration order; keep a separate list of keys for insertion order |
| Java | `ArrayDeque` | `Deque` |
| Java | `PriorityQueue` | `Heap` |
| Java | `BitSet` | `Bitset` |
| Java | `BigInteger.modPow` | `pow_mod(a, b, m)` for Int inputs and a nonnegative exponent |
| Java | `size`, `length` | `Sized`: `a.len` |
| Java | `isEmpty` | `List`: `a.is_empty` |
| Java | `addAll` | `List`: `a.extend(b)` |
| Java | `addFirst`, `offerFirst` | `Deque`: `d.push_front(x)` |
| Java | `pollFirst`, `removeFirst` | `Deque`: `d.pop_front()` returns the first element or None |

## Rust

| From | Operation | CP Lang |
|---|---|---|
| Rust | `windows` | `a.windows(k)` |
| Rust | `chunks` | `a.chunks(k)` |
| Rust | `dedup` | `a.dedup()` |
| Rust | `binary_search` | `std.seq`: `a.bsearch(v => v >= x)` returns the insertion cut, not a match flag |
| Rust | `partition_point` | `std.seq`: `a.bsearch(ok, last: true)` for a true prefix followed by a false suffix |
| Rust | `iter().rev()` | `a.rev` |
| Rust | `fold` | `Seq`: `a.fold(op)` |
| Rust | `scan` | `a.scan(op)` |
| Rust | `find` | `a.find(p)` |
| Rust | `flatten` | `a.flatten()` |
| Rust | `BTreeMap`, `BTreeSet` | `SortedMap`, `SortedSet` |
| Rust | `HashMap`, `HashSet` | `HashMap`, `HashSet` |
| Rust | `VecDeque` | `Deque` |
| Rust | `BinaryHeap` | `Heap` |

## AtCoder Library

| From | Operation | CP Lang |
|---|---|---|
| ACL | `dsu` | `Dsu` |
| ACL | `fenwick_tree` | `Fenwick` |
| ACL | `segtree` | `SegTree` |
| ACL | `lazy_segtree` | `SegTree(op, a, act: f)` |
| ACL | `suffix_array` | `suffix_array(s)` |
| ACL | `lcp_array` | `SuffixArray`: `sa.lcp` |
| ACL | `z_algorithm` | `z_function(s)` |
| ACL | `scc_graph` | `scc(g)` |
| ACL | `mf_graph` | `FlowGraph`: `g.max_flow(s, t)` |
| ACL | `mcf_graph` | `CostFlow`: `g.min_cost_flow(s, t)` |
| ACL | `two_sat` | `TwoSat` |
| ACL | `modint` | `Mod` |
| ACL | `convolution` | `convolve(a, b)` |
| ACL | `floor_sum` | `floor_sum(n, m, a, b)` |
| ACL | `crt` | `crt(r1, m1, r2, m2)` for two congruences |
| ACL | `inv_mod` | `Mod`: `x.inv()` |

## By algorithm name

What a contestant calls the technique, not a library's name for it: a search
for any of these finds the std item on the right.

| From | Algorithm | CP Lang |
|---|---|---|
| Algorithm | `mst`, `minimum spanning tree`, `spanning tree` | `kruskal(edges)`, `prim(weights)` |
| Algorithm | `toposort`, `topological sort`, `topological order` | `topo(g)` |
| Algorithm | `breadth first search`, `flood fill` | `bfs(g, from)` |
| Algorithm | `depth first search` | `dfs(g, from)` |
| Algorithm | `0-1 bfs`, `01 bfs`, `zero one bfs` | `bfs01(g, from)` |
| Algorithm | `shortest path`, `sssp`, `dijkstra's algorithm` | `dijkstra(g, from)` |
| Algorithm | `all pairs shortest path`, `apsp`, `floyd warshall` | `floyd_warshall(mut d)` |
| Algorithm | `strongly connected components`, `tarjan`, `kosaraju` | `scc(g)` |
| Algorithm | `bipartite check`, `bipartite`, `two coloring` | `two_color(g)` |
| Algorithm | `cycle detection`, `find a cycle` | `find_cycle(g)` |
| Algorithm | `articulation points`, `cut vertices`, `biconnected components` | `cut_vertices(g)` |
| Algorithm | `eulerian path`, `euler path`, `hierholzer` | `euler_walk(edges, directed: false)` for undirected edges |
| Algorithm | `2-sat`, `2sat`, `two satisfiability` | `TwoSat` |
| Algorithm | `max flow`, `maximum flow`, `dinic` | `FlowGraph` |
| Algorithm | `min cost flow`, `mcmf`, `min cost max flow` | `CostFlow` |
| Algorithm | `bipartite matching`, `maximum matching`, `hopcroft karp` | `max_matching(adj)` |
| Algorithm | `hungarian`, `hungarian algorithm`, `assignment problem` | `min_weight_matching(w)` |
| Algorithm | `union find`, `disjoint set union`, `disjoint set` | `Dsu` |
| Algorithm | `segment tree`, `range query`, `point update` | `SegTree` |
| Algorithm | `lazy segment tree`, `lazy propagation`, `range update`, `range add`, `range assign` | `SegTree(op, a, act: f)` |
| Algorithm | `remove duplicates`, `unique elements` | `a.dedup()`, `a.distinct()` |
| Algorithm | `frequency table`, `count occurrences`, `histogram` | `Counter`, `xs.tally()` |
| Algorithm | `hash bag` | `Counter` |
| Algorithm | `binary indexed tree`, `bit`, `fenwick tree` | `Fenwick` |
| Algorithm | `sparse table`, `rmq`, `range minimum query` | `SparseTable` |
| Algorithm | `lca`, `lowest common ancestor` | `LcaTable` |
| Algorithm | `binary lifting`, `jump pointers`, `kth ancestor` | `Lift`, `JumpTree` |
| Algorithm | `hld`, `heavy light decomposition`, `heavy path decomposition` | `Rooted` |
| Algorithm | `centroid decomposition`, `centroid` | `Centroids` |
| Algorithm | `euler tour tree`, `ett`, `dynamic forest` | `EulerTourTree` |
| Algorithm | `tree diameter` | `Rooted`: `t.diameter()` |
| Algorithm | `tree depth`, `depth of a node` | `Rooted`: `t.depth(v)` |
| Algorithm | `ncr`, `binomial coefficient`, `n choose k`, `combinations count` | `choose(n, k)`, `Comb` |
| Algorithm | `n choose k mod p`, `binomial coefficient modulo a prime` | `Comb`: `c.choose(n, k)` |
| Algorithm | `factorize`, `prime factorization`, `pollard rho` | `factor(x)` |
| Algorithm | `sieve of eratosthenes`, `prime sieve`, `primes` | `Sieve` |
| Algorithm | `modular inverse`, `modinv` | `inv_mod(a, m)` |
| Algorithm | `binary exponentiation`, `fast power`, `modpow`, `modular exponentiation`, `power mod` | `pow_mod(a, e, m)` |
| Algorithm | `matrix exponentiation`, `matrix power`, `matrix fast power` | `Mat`, `MatPow` |
| Algorithm | `fft`, `fast fourier transform`, `polynomial multiplication` | `ntt(mut a)`, `convolve(a, b)` |
| Algorithm | `sum over subsets`, `sos dp`, `subset dp`, `bitmask dp` | `sos(mut a)`, `subset_sums(a)` |
| Algorithm | `bitmask subsets`, `subset mask` | `Subset` |
| Algorithm | `print with spaces` | `print(a, b)` |
| Algorithm | `xor basis`, `linear basis`, `gaussian elimination mod 2` | `XorBasis` |
| Algorithm | `binary search`, `bisect` | `std.seq`: `a.bsearch(ok)` for a false prefix followed by a true suffix |
| Algorithm | `binary search on the answer` | `r.first_true(ok)` on an integer range |
| Algorithm | `prefix sum`, `prefix sums`, `cumulative sum` | `Prefix(a)`, `a.scan(+)` |
| Algorithm | `difference array`, `imos`, `range add offline` | `Diff` |
| Algorithm | `coordinate compression`, `compress coordinates`, `discretization` | `xs.compress()` |
| Algorithm | `longest increasing subsequence` | `a.lis()` |
| Algorithm | `longest common subsequence` | `lcs(a, b)` |
| Algorithm | `monotonic stack`, `next greater element`, `previous smaller element`, `nearest smaller` | `a.next_smaller()`, `a.prev_smaller()`, `MonoStack` |
| Algorithm | `sliding window minimum`, `sliding window maximum`, `monotonic queue`, `monotonic deque` | `std.window`: `Window(op)`, `a.window_fold(k, op)` |
| Algorithm | `mo's algorithm`, `mo` | `Sweep` |
| Algorithm | `kmp`, `knuth morris pratt`, `failure function` | `prefix_function(s)`, `KmpAutomaton` |
| Algorithm | `z algorithm`, `z array` | `z_function(s)` |
| Algorithm | `string matching`, `substring search`, `pattern search` | `s.find_all(pat)` |
| Algorithm | `string hashing`, `polynomial hash` | `RollingHash` |
| Algorithm | `longest palindrome`, `palindromic substrings`, `manacher's algorithm` | `manacher(s)`, `Palindromes` |
| Algorithm | `aho-corasick`, `multiple pattern matching`, `dictionary matching` | `AhoCorasick` |
| Algorithm | `prefix tree` | `Trie` |
| Algorithm | `integer square root` | `isqrt(n)` |
| Algorithm | `ordered set`, `sorted set` | `SortedSet` |
| Algorithm | `sam` | `SuffixAutomaton` |
| Algorithm | `convex hull trick`, `cht`, `li chao tree` | `LiChao`, `LineContainer` |
| Algorithm | `convex hull`, `graham scan`, `monotone chain` | `convex_hull(pts)` |

## In plain words

How a contestant describes the operation before knowing its name: a search
for any of these finds the std item on the right.

| From | Description | CP Lang |
|---|---|---|
| Algorithm | `first not less than`, `first at least`, `smallest element at least` | `a.first_ge(x)` |
| Algorithm | `first greater than`, `smallest element greater than`, `upper bound` | `a.first_gt(x)` |
| Algorithm | `last not greater than`, `last at most`, `largest element at most` | `a.last_le(x)` |
| Algorithm | `last less than`, `largest element less than`, `predecessor` | `a.last_lt(x)` |
| Algorithm | `sort descending`, `sort decreasing`, `largest first` | `a.sort(by: x => desc(x))` |
