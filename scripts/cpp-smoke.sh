#!/usr/bin/env bash
# cpl-next's emitted C++ under ASan and UBSan on the 20 cases below
# (each a passing case that prints, one per corpus part): programs.rs runs each three ways, the
# C++ one sanitized, against the committed lists. Under a minute once built. pre-push runs it for a
# change to cpl-next-cpp or an ops.rs, and CI's checks part on every push (coordinator 19:14:
# 2214937d4's read past a string literal reached main with no gate catching it).
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
cases="$PWD/target/cpp-smoke-cases.txt"
mkdir -p target && cat > "$cases" <<'CASES'
core-01/inline-if-binds-loosest.cp
core-04/named-product-domain-runs.cp
core-07/step-on-list.cp
core-10/read-negative-range-element.cp
core-13/growable-buffers.cp
matrix/optional/list_first--if_let_loop.cp
std-bag/sortedbag-pop_last-1.cp
std-dp/monotone-minima-empty-shapes.cp
std-geometry/convex-hull-idx-collinear.cp
std-hashmap/flatmap-values-1.cp
std-io/read-all-generic-shapes.cp
std-marks/arena-get-1.cp
std-mod/comb-catalan-derange-small.cp
std-opt/is-some-and-skips-the-predicate-on-none.cp
std-poly/bernoulli-table-zero-is-one.cp
std-range/len-param-takes-a-len.cp
std-seq/step-view-reverses.cp
std-strings/starts-ends-longer-pattern.cp
std-tree/centroids-single-vertex.cp
tools-judge/avx2-max-plus-row-agrees-with-the-loop.cp
CASES
CPL_NEXT_CASES="$cases" \
    cargo test --release -q -p cpl-next --test programs every_case_is_where_the_lists_say -- --exact
