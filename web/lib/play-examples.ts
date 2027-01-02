export const hero = [
  {
    id: 'input',
    title: 'Typed input',
    caption:
      'The limits from the statement are the types. Change 90 to 900 in the input and run: the run stops and names the value.',
  },
  {
    id: 'prefix',
    title: 'Prefix sums',
    caption:
      'The array is 1-based because the statement is. Prefix takes the range the way the statement writes it, so there is no l - 1 to get wrong.',
  },
  {
    id: 'optional',
    title: 'No sentinels',
    caption: 'No answer yet is None, not -1 or INF. max= ignores it, and -1 appears once, where it is printed.',
  },
  {
    id: 'grid',
    title: 'Grids',
    caption: 'The type reads the grid. Rows and columns are different index spaces, so g[c, r] does not compile.',
  },
];

export const lib = [
  {
    id: 'segtree',
    title: 'Segment tree',
    caption: 'Point updates and range minimum. You give SegTree the operation; fold takes the range as the statement writes it.',
  },
  {
    id: 'dijkstra',
    title: 'Dijkstra',
    caption: 'Shortest paths from vertex 1. Unreachable is None, so there is no INF to add to by mistake.',
  },
  { id: 'dsu', title: 'Union-find', caption: 'Dsu over the vertex domain: unite, same, size and the number of components.' },
  {
    id: 'mod',
    title: 'Mod and memo',
    caption: 'Counting paths in a DAG modulo 1e9 + 7. Mod carries the modulus in its type; @memo caches the recursion.',
  },
];

export const play = [{ id: 'stress', title: 'Stress test: fast vs brute', caption: 'Compare both answers on small random inputs.' }];
