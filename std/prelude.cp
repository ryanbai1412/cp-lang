//! The prelude: the names of the standard library every program has
//! without writing a `use`. This file is the one list of them. `cpl
//! check`, `cpl run`, `cpl build`, `cpl lsp` and the playground all read
//! it, and bring in a name from it when a program uses that name and
//! neither declares nor imports its own.
//!
//! A name is added here as a `use` of the module that declares it, so
//! what it is and does is in that module's cp source, not in the
//! compiler. A library module says what it uses: only the program being
//! checked or run gets the prelude.

@role(prelude)
use std.algebra.{
    Each,
    Action,
    Commutative,
    Desc,
    Group,
    Idempotent,
    Monoid,
    Op,
    Ordering,
    Selective,
    Semiring,
    add,
    affine,
    assign,
    assign_add,
    cmp,
    desc,
    each,
    flip,
    minmax,
    pow,
}
use std.bag.{SortedBag, SortedMap, SortedRange, SortedSet}
use std.beats.{BeatsSegTree}
use std.bitset.{Bitset}
use std.deque.{Deque}
use std.hash.{Hash, HashMap, HashSet, splitmix64}
use std.dp.{
    LiChao,
    Line,
    LineContainer,
    MonotoneHull,
    Step,
    aliens,
    backtrack,
    knuth,
    monge_path,
    monotone_minima,
    smawk,
}
use std.dsu.{Dsu, DsuOf, ParityDsu, PotentialDsu}
use std.fenwick.{Fenwick, Fenwick2D}
use std.flow.{
    Arc,
    FlowGraph,
    max_closure,
    circulation,
    general_matching,
    global_min_cut,
    gomory_hu,
    max_bounded_flow,
    max_matching,
    max_weight_general_matching,
    max_weight_matching,
    min_bounded_flow,
    min_vertex_cover,
    min_weight_matching,
}
use std.geometry.{
    ByAngle,
    Location,
    Pt,
    Pt3,
    Vec,
    Vec3,
    locate,
    turn,
    angle_less,
    area2,
    circle_circle_tangents,
    circle_intersect,
    circle_line_intersect,
    circle_tangents,
    circles_union_area,
    circumcenter,
    close,
    closest_pair,
    closest_pair2,
    convex_hull,
    convex_hull_idx,
    cross,
    diameter2,
    dot,
    half_plane_intersect,
    hull_extreme,
    hull_tangents,
    line_dist,
    line_intersect,
    locate_convex,
    lower_hull,
    min_bounding_box,
    minkowski_sum,
    minkowski_upper,
    on_segment,
    polygon_area,
    polygon_cut,
    project,
    reflect,
    same_dir,
    seg_dist,
    segments_meet,
    sign_eps,
    upper_hull,
}
use std.ntt.{Curved, convolve, convolve_2d, ntt, sos}
use std.graph.{
    Functional,
    Graph,
    Lit,
    Target,
    Tree,
    TwoSat,
    Visit,
    Complement,
    Walk,
    adjacency,
    bfs,
    components,
    condense,
    dfs,
    dijkstra,
    floyd_warshall,
    kruskal,
    peel,
    reachable,
    scc,
    topo,
    bellman_ford,
    bfs01,
    blocks,
    bridges,
    complement,
    dial,
    euler_walk,
    find_cycle,
    two_color,
    two_edge_components,
}
use std.grid.{Dir4, Dir8, adj4, adj8, ray, step}
use std.heap.{Heap, MaxHeap, MinHeap, Settle}
use std.interval.{IntervalMap}
use std.io.{Wire, flush, io, read_all, yes}
use std.lazy.{Flip}
use std.marks.{Marks}
use std.matrix.{Mat}
use std.math.{
    BigInt,
    Sign,
    Ratio,
    Sieve,
    bit,
    bit_ceil,
    bit_len,
    bit_width,
    ceil_div,
    choose2,
    clz,
    ctz,
    digits,
    divisors,
    divmod,
    fixed,
    floor_quotients,
    gcd,
    inf,
    isqrt,
    lcm,
    phi,
    popcount,
    abs,
    sqrt,
    floor,
    ceil,
    round,
    trunc,
    sin,
    cos,
    tan,
    asin,
    acos,
    atan2,
    hypot,
    exp,
    ln,
    pow_mod,
    sign,
    to_str,
    choose,
    crt,
    crt_all,
    divisors_from_factors,
    ext_gcd,
    factor,
    floor_sum,
    inv_mod,
    is_prime,
    mod_log,
    mod_sqrt,
    mul_mod,
    primitive_root,
    sieve_multiplicative,
}
use std.mo.{mo}
use std.mod.{Comb, Mod}
use std.opt.{and_then, is_none_or, is_some_and}
use std.prefix.{Diff, Prefix, scan}
use std.rand.{shuffle, Random}
use std.range.{Len, RealRange, RingRange}
use std.raw.{todo}
use std.search.{
    split_best,
    ternary_max,
    ternary_min,
    dinkelbach,
    parallel_bsearch,
}
use std.segtree.{SegTree}
use std.window.{Sweep, Undo, Undoing, Window, track, undoing, window_fold}
use std.memo.{MemoTable}
use std.seq.{
    Bidir,
    Compressed,
    Indexed,
    Keyed,
    Positional,
    Seq,
    Sized,
    Rev,
    RingSlice,
    Slice,
    Stepped,
    Perm,
    buckets,
    chain,
    chunks,
    compress,
    cyclic_pairs,
    dedup,
    deduped,
    distinct,
    drop_while,
    each,
    equal_range,
    find,
    first_gt,
    flat_map,
    flatten,
    get_or_insert,
    group,
    inverse,
    inversions,
    is_sorted,
    is_subsequence,
    iterate,
    last_lt,
    len,
    lis,
    next_permutation,
    select,
    adjacent,
    Anchor,
    Ties,
    Track,
    pairs,
    partition,
    prev_permutation,
    product,
    all,
    any,
    count,
    prod,
    step,
    sum,
    reduce,
    reverse,
    reversed,
    rotate_left,
    rotate_right,
    rotated_left,
    rotated_right,
    runs,
    span,
    take_while,
    windows,
    zip,
    IndexMut,
    IndexSet,
    IndexedMut,
}
use std.hashmap.{Counter, tally}
use std.pair.{Pair}
use std.poly.{binomial_transform, eval}
use std.sparse.{SparseTable}
use std.subset.{Subset}
use std.strings.{
    Palindromes,
    RollingHash,
    SuffixArray,
    borders,
    common_prefix_len,
    common_suffix_len,
    digit,
    ends_with,
    find_all,
    lower,
    lyndon_factorization,
    manacher,
    min_rotation,
    overlap,
    period,
    prefix_function,
    repeat,
    starts_with,
    upper,
    z_function,
    is_palindrome,
    lyndon_runs,
    suffix_array,
}
use std.tree.{JumpTree, KruskalTree, LcaTable, Lift, PreferredPaths, Rooted, kruskal_tree}

use std.ops.{Bounded, Add, Alike, BitAnd, BitOr, BitXor, Contains, Div, Eq, FromInt, Mul, Neg, One, Ord, Pow, Rem, Sub, Zero, max, min}

use std.clone.{Clone}
use std.convert.{Into}
use std.default.{Default}
use std.domains.{Cut, Domain, Index, Ordered, RangeEnds, check_value}
use std.list.{Array, List, Str}
use std.map.{Map, Set}
use std.mem.{swap}
use std.optional.{Optional, Some}
use std.ranges.{Range, slice, slice_ends, sub_range, sub_range_ends}
use std.read.{Input, Read, read, read_line}
use std.show.{Pack, Show, print, write}
use std.stream.{rand}
use std.tuple.{Tuple1, Tuple2, Tuple3, Tuple4}