# Comparative inventory

Common operations from the C++ STL, Python builtins and `itertools`,
Java's collections, Rust's iterators and collections, and the AtCoder Library, each with its
CP Lang spelling (rule `std-api/R15`). The left-hand names are also the alias
table: searching for one finds the std name on the right
(handbook/domains/stdlib.md, "Findable without knowing the name"):
`cpl doc` gives each std item the names on the left as its `aliases`.
cpl-doc's `every_inventory_name_finds_its_std_spelling` fails when a
spelling names something std doesn't document.

| From | Operation | CP Lang |
|---|---|---|
| C++ | `sort`, `stable_sort` | `a.sort()`, `sorted(a)` |
| C++ | `lower_bound` | `a.first_ge(x)` |
| C++ | `upper_bound` | `a.first_gt(x)` |
| C++ | `partition_point` | `a.bsearch(ok)` |
| C++ | `next_permutation` | `a.next_permutation()` |
| C++ | `reverse` | `a.reverse()`, the view `a.rev` |
| C++ | `accumulate` | `a.sum()`, `a.fold(op)` |
| C++ | `partial_sum` | `a.scan(+)`, `prefix_fold(+, a)` |
| C++ | `unique` | `a.dedup()` |
| C++ | `min_element`, `max_element` | `a.min()!.key`, `a.max()!.key` (entries, R07.9.8) |
| C++ | `count` | `a.count(x)` |
| C++ | `nth_element` | `a.select(k)` |
| C++ | `rotate` | `rotate_left(a, k)` |
| C++ | `swap` | `swap(a, i, j)` |
| C++ | `gcd`, `lcm` | `gcd(a, b)`, `lcm(a, b)` |
| C++ | `priority_queue` | `Heap` |
| C++ | `set` | `SortedSet` |
| C++ | `multiset` | `SortedBag` |
| C++ | `map` | `SortedMap` |
| C++ | `unordered_map`, `unordered_set` | `HashMap`, `HashSet` |
| C++ | `unordered_multiset` | `Counter` |
| C++ | `deque` | `Deque` |
| C++ | `bitset` | `Bitset` |
| C++ | `push_back`, `emplace_back` | `a.push(x)` |
| C++ | `pop_back` | `a.pop()` |
| C++ | `size`, `length` | `a.len` |
| C++ | `empty` | `a.is_empty` |
| C++ | `front`, `back` | `a.first`, `a.last` |
| Python | `sorted` | `sorted(a)` |
| Python | `reversed` | `a.rev` |
| Python | `sum`, `min`, `max`, `any`, `all` | `a.sum()`, `a.min()`, `a.max()`, `a.any(p)`, `a.all(p)` |
| Python | `enumerate` | `a.items` |
| Python | `defaultdict` | `HashMap` |
| Python | `zip` | `zip(a, b)` |
| Python | `pow(a, b, m)` | `pow(a, b)` over `Mod` |
| Python | `math.comb` | `choose(n, k)` |
| Python | `math.isqrt` | `isqrt(n)` |
| Python | `collections.Counter` | `xs.tally()`, `Counter` |
| Python | `collections.deque` | `Deque` |
| Python | `heapq` | `Heap` |
| Python | `bisect_left`, `bisect_right` | `a.first_ge(x)`, `a.first_gt(x)` |
| Python | `itertools.accumulate` | `a.scan(+)` |
| Python | `itertools.groupby` | `a.runs()` |
| Python | `itertools.permutations` | `permutations(a)` |
| Python | `itertools.combinations` | `combinations(a, k)` |
| Python | `itertools.product` | `product(a, b)` |
| Python | `itertools.chain` | `chain(a, b)` |
| Python | `itertools.takewhile`, `dropwhile` | `a.take_while(p)`, `a.drop_while(p)` |
| Python | `random.shuffle` | `shuffle(a)` |
| Python | `append` | `a.push(x)` |
| Python | `appendleft` | `d.push_front(x)` |
| Python | `popleft` | `d.pop_front()` |
| Java | `ArrayList` | `List` |
| Java | `Arrays.sort`, `Collections.sort` | `a.sort()`, `sorted(a)` |
| Java | `Collections.reverse` | `a.reverse()`, the view `a.rev` |
| Java | `Collections.shuffle` | `shuffle(a)` |
| Java | `Collections.swap` | `swap(a, i, j)` |
| Java | `TreeMap`, `TreeSet` | `SortedMap`, `SortedSet` |
| Java | `LinkedHashMap`, `HashMap`, `HashSet` | `HashMap`, `HashMap`, `HashSet` |
| Java | `ArrayDeque` | `Deque` |
| Java | `PriorityQueue` | `Heap` |
| Java | `BitSet` | `Bitset` |
| Java | `BigInteger.modPow` | `pow(a, b)` over `Mod` |
| Java | `size`, `length` | `a.len` |
| Java | `isEmpty` | `a.is_empty` |
| Java | `addAll` | `a.extend(b)` |
| Java | `addFirst`, `offerFirst` | `d.push_front(x)` |
| Java | `pollFirst`, `removeFirst` | `d.pop_front()` |
| Java | `containsKey` | `m.has(k)` |
| Rust | `windows` | `a.windows(k)` |
| Rust | `chunks` | `a.chunks(k)` |
| Rust | `dedup` | `a.dedup()` |
| Rust | `binary_search`, `partition_point` | `a.bsearch(ok)` |
| Rust | `iter().rev()` | `a.rev` |
| Rust | `fold`, `scan` | `a.fold(op)`, `a.scan(op)` |
| Rust | `find` | `a.find(p)` |
| Rust | `flatten` | `a.flatten()` |
| Rust | `cycle` | `a.cycle()` |
| Rust | `BTreeMap`, `BTreeSet` | `SortedMap`, `SortedSet` |
| Rust | `HashMap`, `HashSet` | `HashMap`, `HashSet` |
| Rust | `VecDeque` | `Deque` |
| Rust | `BinaryHeap` | `Heap` |
| ACL | `dsu` | `Dsu` |
| ACL | `fenwick_tree` | `Fenwick` |
| ACL | `segtree` | `SegTree` |
| ACL | `lazy_segtree` | `SegTree(op, a, act: f)` |
| ACL | `suffix_array`, `lcp_array` | `suffix_array(s)`, `lcp(s, sa)` |
| ACL | `z_algorithm` | `z_function(s)` |
| ACL | `scc_graph` | `scc(g)` |
| ACL | `mf_graph` | `max_flow(g, s, t)` |
| ACL | `mcf_graph` | `min_cost_flow(g, s, t)` |
| ACL | `two_sat` | `TwoSat` |
| ACL | `modint` | `Mod` |
| ACL | `convolution` | `ntt(a, b)` |
| ACL | `floor_sum` | `floor_sum(n, m, a, b)` |
| ACL | `crt` | `crt(r, m)` |
| ACL | `inv_mod` | `x.inv` on `Mod` |

## By algorithm name

What a contestant calls the technique, not a library's name for it: a search
for any of these finds the std item on the right.

| From | Algorithm | CP Lang |
|---|---|---|
| Algorithm | `mst`, `minimum spanning tree`, `spanning tree` | `kruskal(g)`, `prim(g)` |
| Algorithm | `toposort`, `topological sort`, `topological order` | `topo(g)` |
| Algorithm | `breadth first search`, `flood fill` | `bfs(g, from)` |
| Algorithm | `depth first search` | `dfs(g, from)` |
| Algorithm | `0-1 bfs`, `01 bfs`, `zero one bfs` | `bfs01(g, from)` |
| Algorithm | `shortest path`, `sssp`, `dijkstra's algorithm` | `dijkstra(g, from)` |
| Algorithm | `all pairs shortest path`, `apsp`, `floyd warshall` | `floyd_warshall(d)` |
| Algorithm | `strongly connected components`, `tarjan`, `kosaraju` | `scc(g)` |
| Algorithm | `bipartite check`, `bipartite`, `two coloring` | `two_color(g)` |
| Algorithm | `cycle detection`, `find a cycle` | `find_cycle(g)` |
| Algorithm | `articulation points`, `cut vertices`, `biconnected components` | `cut_vertices(g)` |
| Algorithm | `eulerian path`, `euler path`, `hierholzer` | `euler_walk(g)` |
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
| Algorithm | `binary indexed tree`, `bit`, `fenwick tree` | `Fenwick` |
| Algorithm | `sparse table`, `rmq`, `range minimum query` | `SparseTable` |
| Algorithm | `lca`, `lowest common ancestor` | `LcaTable` |
| Algorithm | `binary lifting`, `jump pointers`, `kth ancestor` | `Lift`, `JumpTree` |
| Algorithm | `hld`, `heavy light decomposition`, `heavy path decomposition` | `Rooted` |
| Algorithm | `centroid decomposition`, `centroid` | `Centroids` |
| Algorithm | `euler tour tree`, `ett`, `dynamic forest` | `EulerTourTree` |
| Algorithm | `tree diameter` | `t.diameter()` on `Rooted` |
| Algorithm | `ncr`, `binomial coefficient`, `n choose k`, `combinations count` | `choose(n, k)`, `Comb` |
| Algorithm | `factorize`, `prime factorization`, `pollard rho` | `factor(x)` |
| Algorithm | `sieve of eratosthenes`, `prime sieve`, `primes` | `Sieve` |
| Algorithm | `modular inverse`, `modinv` | `inv_mod(a, m)` |
| Algorithm | `binary exponentiation`, `fast power`, `modpow` | `pow_mod(a, e, m)` |
| Algorithm | `matrix exponentiation`, `matrix power`, `matrix fast power` | `Mat`, `MatPow` |
| Algorithm | `fft`, `fast fourier transform`, `polynomial multiplication` | `ntt(a, b)`, `convolve(a, b)` |
| Algorithm | `sum over subsets`, `sos dp`, `subset dp`, `bitmask dp` | `sos(a)`, `subset_sums(a)` |
| Algorithm | `xor basis`, `linear basis`, `gaussian elimination mod 2` | `XorBasis` |
| Algorithm | `binary search`, `binary search on the answer`, `bisect` | `bsearch(ok)`, `first_ge(x)` |
| Algorithm | `prefix sum`, `prefix sums`, `cumulative sum` | `Prefix(a)`, `scan(a)` |
| Algorithm | `difference array`, `imos`, `range add offline` | `Diff` |
| Algorithm | `coordinate compression`, `compress coordinates`, `discretization` | `compress(xs)` |
| Algorithm | `longest increasing subsequence` | `lis(a)` |
| Algorithm | `longest common subsequence` | `lcs(a, b)` |
| Algorithm | `monotonic stack`, `next greater element`, `previous smaller element`, `nearest smaller` | `next_smaller(a)`, `prev_smaller(a)`, `MonoStack` |
| Algorithm | `sliding window minimum`, `sliding window maximum`, `monotonic queue`, `monotonic deque` | `Window(op)`, `window_fold(op, k)` |
| Algorithm | `mo's algorithm`, `mo` | `Sweep` |
| Algorithm | `kmp`, `knuth morris pratt`, `failure function` | `prefix_function(s)`, `KmpAutomaton` |
| Algorithm | `z algorithm`, `z array` | `z_function(s)` |
| Algorithm | `string matching`, `substring search`, `pattern search` | `find_all(s, pat)` |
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
| Algorithm | `first not less than`, `first at least`, `smallest element at least` | `first_ge(x)` |
| Algorithm | `first greater than`, `smallest element greater than`, `upper bound` | `first_gt(x)` |
| Algorithm | `last not greater than`, `last at most`, `largest element at most` | `last_le(x)` |
| Algorithm | `last less than`, `largest element less than`, `predecessor` | `last_lt(x)` |
| Algorithm | `sort descending`, `sort decreasing`, `largest first` | `a.sort(by: x => desc(x))` |
