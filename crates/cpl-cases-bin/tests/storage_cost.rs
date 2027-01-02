//! Deterministic work budgets for generated release C++. Instrument just the
//! test translation unit, leaving the submission runtime and timed builds alone.
use cpl_api::dev::Build;
use cpl_api::{Change, FileId, Workspace};
use cpl_cases::run::{run_within, storage};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

#[cfg(not(target_arch = "wasm32"))]
#[global_allocator]
static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

// Emit the same readable C++ as cpl-dev --release --cpp. Each case gets a
// separate database, with std checked once for the whole test process.
fn emit(path: &Path) -> String {
    let mut ws = Workspace::disk_release_warm();
    let file = FileId::new(&path.to_string_lossy());
    ws.apply(vec![Change::SetText {
        file: file.clone(),
        text: std::fs::read_to_string(path).unwrap().into(),
    }]);
    let program = ws
        .snapshot()
        .build(&file, &Build::default())
        .unwrap()
        .unwrap_or_else(|errors| panic!("{}: {errors:?}", path.display()));
    program.cpp_readable().unwrap()
}

fn build(case: &str) -> PathBuf {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(case);
    let cpp = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || emit(&path))
        .unwrap()
        .join()
        .unwrap();
    storage::build(&cpp).expect("g++ builds the instrumented program")
}

fn work(bin: &Path, input: &str, expected: &str) -> (usize, usize) {
    let out = run_within(Command::new(bin), input.as_bytes(), Duration::from_secs(5));
    assert_eq!(out.status, Some(0), "{}", out.stderr);
    assert_eq!(out.stdout.trim(), expected);
    // Captured by the test harness and printed on a budget failure.
    eprint!("{}", out.stderr);
    let mut rows = out.stderr.lines();
    assert_eq!(
        rows.next(),
        Some("line allocated_bytes copied_bytes allocations clones")
    );
    let mut total = (0, 0);
    for row in rows {
        let fields: Vec<usize> = row.split_whitespace().map(|v| v.parse().unwrap()).collect();
        let [_, allocated, copied, _, _] = fields[..] else {
            panic!("bad storage counters: {row}");
        };
        total.0 += allocated;
        total.1 += copied;
    }
    total
}

#[test]
fn inserting_and_removing_rows_move_their_buffers() {
    let bin = build("spec/conformance/std-seq/insert-remove-front-middle-end.cp");
    let (_, copied) = work(&bin, "", "0 9 1 2 3 4 5 7\n1 2 3 4 5\n9 0 7 3 1 2 4");
    assert_eq!(copied, 0);
}

#[test]
fn reading_two_fields_of_a_lent_node_never_clones_its_list() {
    let bin = build("spec/conformance/core-05/read-through-a-lend-copies-no-node.cp");
    let (_, copied) = work(&bin, "", "2 3");
    assert_eq!(copied, 0);
}

#[test]
fn a_completed_sort_does_not_force_a_snapshot_at_every_walk() {
    let bin = build("spec/conformance/core-05/stable-walk-source.cp");
    for n in [16, 128, 1024] {
        let expected = (4 * (n * n - 1)).to_string();
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn a_mutable_string_keeps_the_literal_buffer() {
    let bin = build("spec/conformance/core-02/str-index-assign.cp");
    let (allocated, copied) = work(&bin, "", "azc");
    // Three literal bytes, one newline and four bytes for the output line.
    assert_eq!(copied, 0);
    assert!(allocated <= 8, "allocated {allocated}");
}

#[test]
fn a_literal_a_loop_only_reads_is_built_once() {
    let bin = build("spec/conformance/core-05/literal-read-in-loop.cp");
    for n in [0usize, 1, 5, 1000] {
        let hits = 2 * (n / 5) + (n % 5).saturating_sub(2).min(2);
        let expected = (n + 2 * hits).to_string();
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
        // Five literal bytes, and a doubling output line for the digits.
        assert!(allocated <= 5 + 16, "n={n}: allocated {allocated}");
    }
}

#[test]
fn walking_owned_variadic_arguments_reuses_their_buffers() {
    let bin = build("spec/conformance/core-06/recipe-pack-owned-walk.cp");
    for n in [128, 256, 512] {
        let expected = format!("2 1 2 {}", 3 * n * n);
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0);
        assert!(allocated <= 16 * n + 256, "n={n}: allocated {allocated}");
    }
}

#[test]
fn sparse_tables_only_copy_the_large_payload_at_level_zero() {
    let bin = build("spec/conformance/std-sparse/skewed-payload.cp");
    for n in [5, 64, 257] {
        let expected = format!("{n} 0 {n} 0 {n} 0");
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected);
        // Each table owns one copy of the n integers at the first key.
        assert!(copied <= 3 * 8 * n, "n={n}: copied {copied}");
    }
}

#[test]
fn predicate_folds_stream_filtered_and_nested_tests() {
    let bin = build("spec/conformance/core-01/generator-test-laziness.cp");
    for n in [7usize, 256, 4096] {
        let tests = 2 * n.div_ceil(2);
        let expected = format!("YES 2 1\nNO 2\n{} {tests}\nYES\n1 2\n{n}", tests / 2);
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected);
        // One integer row, its list header and the formatted output.
        assert!(allocated <= 8 * n + 256, "n={n}: allocated {allocated}");
        assert!(copied <= 64, "n={n}: copied {copied}");
    }
}

#[test]
fn a_generator_fold_only_saves_the_winning_key() {
    for case in [
        "spec/conformance/core-01/generator-row-key.cp",
        "spec/conformance/core-01/generator-global-row-key.cp",
    ] {
        let bin = build(case);
        for n in [64, 128, 256] {
            let expected = format!("{n} {0} {n} {0}", n - 1);
            let (_, copied) = work(&bin, &format!("{n}\n"), &expected);
            assert!(copied <= n * 8, "{case}: n={n}, copied={copied}");
        }
    }
}

#[test]
fn rejected_candidates_do_not_copy_the_winning_row() {
    let bin = build("spec/conformance/core-07/extreme-rows.cp");
    for n in [64, 128, 256] {
        let expected = format!("0 0 {0} {0}", n - 1);
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected);
        // Each fold can save the winning value and its keyed entry once.
        assert!(copied <= 4 * n * 8, "n={n}, copied={copied}");
    }
}

#[test]
fn missed_rebased_searches_borrow_every_row() {
    let bin = build("spec/conformance/core-07/rebased-search.cp");
    for n in [32, 64, 128] {
        let expected = format!("1 1 {}", n * (n - 1) / 2);
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn searching_the_hub_of_a_star_copies_at_most_linear_storage() {
    let bin = build("corpus/problems/btoi17p1/port.cp");
    // Each leaf searches the same high-degree row. Copying it once per
    // search costs n² words even though the whole graph has 2(n-1) arcs.
    for n in [256, 512, 1024] {
        let mut input = format!("{n} 2\n{}", n - 1);
        for v in 1..n {
            write!(input, " {v}").unwrap();
        }
        input.push('\n');
        input.push_str(&"1 0\n".repeat(n - 1));
        let (_, copied) = work(&bin, &input, "2");
        assert!(copied <= 64 * n, "n={n}: copied {copied}");
    }
}

#[test]
fn counted_comprehension_allocates_once() {
    let bin = build("spec/conformance/core-01/counted-list-room.cp");
    for n in [255usize, 512, 1025] {
        let expected = format!("1 {n} {} 0 0", n * (n - 1) / 2);
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0);
        // One Int per item and a small allowance for IO.
        assert!(allocated <= 8 * n + 256, "n={n}: allocated {allocated}");
    }
}

#[test]
fn bounded_comprehensions_reserve_their_exact_width() {
    let bin = build("spec/conformance/core-01/bounded-list-room.cp");
    for n in [1usize, 255, 512, 1025] {
        let expected = format!("1 {n} {n} {} 0 0", n - 1);
        let input = format!("{n} 7 {}\n", n + 6);
        let (allocated, copied) = work(&bin, &input, &expected);
        assert_eq!(copied, 0);
        // Three lists of at most n Ints each and a small allowance for IO.
        assert!(allocated <= 3 * 8 * n + 256, "n={n}: allocated {allocated}");
    }
}

#[test]
fn bfs_reuses_the_queue_for_settling_order() {
    let bin = build("corpus/problems/btoi16p1/port.cp");
    // On a ring, each of n searches visits all n vertices. At powers of
    // two, growing one queue and the sum's list costs under 32 bytes per
    // visit, on top of 16 for distances. The unused parent table needs
    // one cell per search. Allow linear setup.
    for n in [256usize, 512, 1024] {
        let mut input = format!("{n}\n");
        for i in 0..n {
            let prev = (i + n - 1) % n + 1;
            let next = (i + 1) % n + 1;
            input.push_str(&format!("2 {prev} {next}\n"));
        }
        let expected = n + n * n / 4;
        let (allocated, _) = work(&bin, &input, &expected.to_string());
        assert!(
            allocated <= 48 * n * n + 256 * n,
            "n={n}: allocated {allocated}"
        );
    }
}

#[test]
fn write_only_cells_keep_effects_and_observable_siblings() {
    let bin = build("spec/conformance/core-05/write-only-cells.cp");
    for n in [256, 512, 1024] {
        let expected = format!("{n} {} 1 {n} 3", n * (n + 1) / 2);
        let (allocated, _) = work(&bin, &format!("{n}\n"), &expected);
        // Two same-typed tables and the table read through a mutable
        // binding retain all cells. The Mark table costs one record.
        assert!(allocated <= 48 * n + 256, "n={n}: allocated {allocated}");
    }
}

#[test]
fn clique_pivot_scores_need_no_temporary_bitsets() {
    let bin = build("spec/conformance/std-graph/clique-complete.cp");
    for n in [64usize, 129, 256] {
        let expected = format!("{} {n}", n - 2);
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
        // One adjacency row and four sets per level (union, candidates,
        // child P and child X). The vertex lists grow by doubling, so
        // allow for their full capacity just past a power of two.
        let row_bytes = n.div_ceil(64) * 8;
        let budget = (5 * n + 2) * row_bytes + 64 * n + 64 * n.next_power_of_two();
        assert!(allocated <= budget, "n={n}: allocated {allocated}");
    }
}

#[test]
fn bit_counts_only_allocate_the_three_bitsets() {
    let bin = build("spec/conformance/std-bitset/count-storage.cp");
    for n in [0usize, 1, 63, 64, 65, 256, 512, 1024] {
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &(2 * n * n).to_string());
        assert_eq!(copied, 0, "n={n}");
        let words = n.div_ceil(64);
        assert!(
            allocated <= 3 * words * 8 + 64,
            "n={n}: allocated {allocated}"
        );
    }
}

#[test]
fn matrix_membership_only_copies_the_initial_bitset() {
    let bin = build("spec/conformance/std-bitset/matrix-membership.cp");
    for n in [63usize, 64, 65, 256, 512, 1024] {
        let (_, copied) = work(&bin, &format!("{n}\n"), &n.to_string());
        // Filling the one-cell matrix may copy its initializer once.
        assert!(copied <= n.div_ceil(64) * 8, "n={n}: copied {copied}");
    }
}

#[test]
fn indexed_intersections_copy_only_the_initializer() {
    let bin = build("spec/conformance/std-bitset/indexed-intersection.cp");
    for n in [63usize, 64, 65, 256, 512, 1024] {
        let expected = n * (n + 1) / 2;
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected.to_string());
        assert!(copied <= n.div_ceil(64) * 8, "n={n}: copied {copied}");
    }
}

#[test]
fn computed_keys_never_copy_the_row() {
    let bin = build("bench/zero-cost/computed_index/abstract.cp");
    for n in [256, 512, 1024] {
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &n.to_string());
        eprintln!("n={n}: {allocated} bytes allocated, {copied} copied");
        assert_eq!(copied, 0);
        assert!(
            allocated <= n * 8 + 64,
            "expected at most one row plus decimal I/O, got {allocated} bytes"
        );
    }
}

#[test]
fn counted_array_list_reads_borrow_the_buffer() {
    let bin = build("spec/conformance/core-02/counted-array-list-reads.cp");
    for n in [256, 512, 1024] {
        let sum = n * (n - 1) / 2;
        let expected = format!("{sum} {}", n / 4 * 10);
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
        assert!(
            allocated <= (n + 4) * 8 + 128,
            "n={n}: allocated {allocated}"
        );
    }
}

#[test]
fn list_reads_through_a_counted_array_borrow_the_buffer() {
    let bin = build("spec/conformance/core-02/list-counted-array-reads.cp");
    for n in [256, 512, 1024] {
        let sum = n * (n - 1) / 2;
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &sum.to_string());
        assert_eq!(copied, 0, "n={n}");
        // One geometrically grown list and decimal I/O.
        assert!(allocated <= 2 * n * 8 + 64, "n={n}: allocated {allocated}");
    }
}

#[test]
fn owned_array_list_grows_without_cloning_the_original() {
    let bin = build("spec/conformance/core-02/counted-array-owned-list.cp");
    for n in [0, 1, 65, 257] {
        let expected = format!("{} {}", n + 1, (n * n - n) / 2 + 10);
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
        // One original buffer, one doubled on push, and decimal I/O.
        assert!(allocated <= 3 * n * 8 + 128, "n={n}: allocated {allocated}");
    }
}

#[test]
fn table_fills_allocate_once_per_buffer() {
    let bin = build("spec/conformance/core-04/table-fill-count.cp");
    for n in [0, 17, 33, 65] {
        let input = format!("{n} 42\n");
        let expected = format!("{n} {} 42", n * n);
        let (allocated, copied) = work(&bin, &input, &expected);
        eprintln!("n={n}: {allocated} bytes allocated, {copied} copied");
        assert_eq!(copied, 0, "n={n}");
        // One row and one square table, plus decimal I/O. A dimension
        // just above a power of two exposes geometric buffer growth.
        assert!(
            allocated <= (n + n * n) * 8 + 128,
            "n={n}: allocated {allocated}"
        );
    }
}

#[test]
fn reading_counted_rows_reserves_each_buffer() {
    let bin = build("spec/conformance/core-10/read-counted-rows-of-ranges.cp");
    for n in [0, 65, 257, 1025] {
        let row = format!("{n} {}\n", "1 ".repeat(n));
        let expected = format!("{n}\n{n}");
        let (allocated, copied) = work(&bin, &row.repeat(2), &expected);
        assert_eq!(copied, 0, "n={n}");
        // Two rows of Ints plus the outer pair of list headers and decimal I/O.
        assert!(allocated <= 2 * n * 8 + 256, "n={n}: allocated {allocated}");
    }
}

#[test]
fn superset_sos_storage_grows_with_the_table() {
    let bin = build("bench/dp/per_bit_sos.cp");
    for k in [8, 9, 10] {
        let (allocated, copied) = work(&bin, &format!("1\n1 {k}\n0\n0\n"), "0");
        eprintln!("k={k}: {allocated} bytes allocated, {copied} copied");
        // k rows of counts and one DP row, plus input and list metadata.
        // Repacking a row into the table must transfer its buffer.
        let table = (k + 1) * (1 << k) * 8;
        assert_eq!(copied, 0);
        assert!(allocated <= table + 4096, "allocated {allocated} bytes");
    }
}

#[test]
fn graph_builders_store_each_projected_arc_once() {
    let bin = build("spec/conformance/std-graph/keep-once-per-arc.cp");
    for n in [8, 64, 256] {
        let arcs = 2 * n;
        let expected = format!("{n} {n} {n}\n{arcs} {arcs} {n} {n}");
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
        // One edge array, three arcs per edge and three n-element payloads.
        assert!(allocated <= 192 * n + 128, "n={n}: allocated {allocated}");
    }
}

#[test]
fn walking_a_weighted_view_borrows_the_graph() {
    let bin = build("spec/conformance/std-graph/walk-weighted-view.cp");
    for n in [256, 512, 1024] {
        let expected = (n - 1) * (n - 1);
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected.to_string());
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn scalar_returns_borrow_the_projected_list() {
    let bin = build("spec/conformance/core-05/projected-list-reads.cp");
    for n in [256, 512, 1024] {
        let total = n * n + n * (n - 1) / 2;
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &total.to_string());
        assert_eq!(copied, 0, "n={n}");
        assert!(allocated <= 2 * n * 8 + 64, "n={n}: allocated {allocated}");
    }
}

#[test]
fn scalar_reads_and_walks_borrow_nested_lists() {
    let bin = build("spec/conformance/core-05/nested-list-reads.cp");
    for n in [256, 512, 1024] {
        let total = n * n + n * (n + 1) / 2 + n + 3 * n;
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &total.to_string());
        assert_eq!(copied, 0, "n={n}");
        // Three growing lists, the outer table and decimal I/O.
        assert!(
            allocated <= 3 * 2 * n * 8 + 256,
            "n={n}: allocated {allocated}"
        );
    }
}

#[test]
fn walking_the_stored_tree_order_borrows_its_buffer() {
    let bin = build("corpus/problems/aac5p3/port.cp");
    // One skier visits every vertex of a chain in breadth-first order.
    for n in [256, 512, 1024] {
        let mut input = format!("{n} 1\n");
        for i in 1..n {
            input.push_str(&format!("{i} {} 1\n", i + 1));
        }
        input.push_str("1\n");
        let (_, copied) = work(&bin, &input, "1\n".repeat(n).trim_end());
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn graph_callbacks_walk_the_original_storage() {
    let bin = build("corpus/problems/apio09p3/port.cp");
    // One component per vertex. Both SCC and condensation ask for
    // successors at every vertex, through separate generator callbacks.
    for n in [256, 512, 1024] {
        let mut input = format!("{n} {}\n", n - 1);
        for i in 1..n {
            input.push_str(&format!("{i} {}\n", i + 1));
        }
        input.push_str(&"1\n".repeat(n));
        input.push_str(&format!("1 1\n{n}\n"));
        let (_, copied) = work(&bin, &input, &n.to_string());
        // Transfer the component array and walk each row of the DAG in place.
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn building_a_weighted_tree_and_swapping_subtree_maps_transfer_storage() {
    // On a path every parent takes a map one entry larger than the last.
    // A deep copy in the exchange makes this small-to-large merge quadratic.
    let bin = build("corpus/problems/ioi11p2/port.cp");
    for n in [256, 512, 1024] {
        let mut input = format!("{n} {}\n", n - 1);
        for i in 1..n {
            input.push_str(&format!("{} {i} 1\n", i - 1));
        }
        let (allocated, copied) = work(&bin, &input, &(n - 1).to_string());
        eprintln!("n={n}: {allocated} bytes allocated, {copied} copied");
        // The weighted constructor can take the freshly built graph as well.
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn radix_sort_moves_payloads_once_the_key_order_is_known() {
    let bin = build("spec/conformance/std-seq/radix-signed-payload.cp");
    for width in [1, 32, 1024] {
        let (_, copied) = work(&bin, &format!("{width}\n"), "3 1 5 2 0 4");
        assert_eq!(copied, 0, "width={width}");
    }
}

#[test]
fn stable_sort_allocates_each_buffer_once() {
    let bin = build("bench/rss/sort_pairs.cp");
    for n in [32, 33, 257, 1025] {
        let mut input = format!("{n}\n");
        for i in (1..=n).rev() {
            input.push_str(&format!("{i} {}\n", n - i));
        }
        let (allocated, copied) = work(&bin, &input, "1");
        // Input pairs, cached keys and positions. A single insertion
        // run needs no merge buffer. Allow a constant amount for I/O.
        let bytes_per_item = 16 + 16 + 8 + if n > 32 { 8 } else { 0 };
        assert!(
            allocated <= n * bytes_per_item + 128,
            "n={n}: allocated {allocated}"
        );
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn successful_searches_only_allocate_for_io() {
    let bin = build("spec/conformance/std-search/endpoint-calls.cp");
    for n in [256, 512, 1024] {
        let expected = format!("{} {}", 10 * n, 3 * n);
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
        assert!(allocated <= 128, "n={n}: allocated {allocated}");
    }
}

#[test]
fn forwarded_predicates_borrow_the_captured_list() {
    let bin = build("spec/conformance/core-05/closure-lends-captured-list.cp");
    for n in [256, 512, 1024] {
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &(n / 2).to_string());
        assert_eq!(copied, 0, "n={n}");
        // One growing list plus a singleton set and decimal I/O.
        assert!(allocated <= 2 * n * 8 + 256, "n={n}: allocated {allocated}");
    }
}

#[test]
fn a_second_read_does_not_clone_the_borrowed_row() {
    let bin = build("spec/conformance/core-05/repeated-row-reads.cp");
    for n in [1, 128, 1024] {
        let expected = (n + n * (n + 1) / 2).to_string();
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn searches_between_row_replacements_borrow_the_row() {
    let bin = build("spec/conformance/core-05/indexed-row-between-writes.cp");
    for n in [256, 512, 1024] {
        let expected = format!("{} 1\n12 2", n * (n - 1));
        let (allocated, copied) = work(&bin, &format!("2\n{n}\n4\n"), &expected);
        // Each case builds two growing rows and transfers both into place.
        let rows = 2 * (n + 4) * 8;
        assert_eq!(copied, 0, "n={n}");
        assert!(allocated <= 2 * rows + 512, "n={n}: allocated {allocated}");
    }
}

#[test]
fn starting_a_walk_does_not_copy_the_indexed_row() {
    let bin = build("spec/conformance/core-05/indexed-row-walk.cp");
    for n in [256, 512, 1024] {
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &(3 * n).to_string());
        assert_eq!(copied, 0, "n={n}");
        // Two geometrically grown rows plus the outer list and I/O.
        assert!(
            allocated <= 2 * 2 * n * 8 + 128,
            "n={n}: allocated {allocated}"
        );
    }
}

#[test]
fn indexed_rows_are_borrowed_for_bindings_and_method_calls() {
    for (case, rows) in [
        ("let-heap-element-lends-no-copy", 1),
        ("method-on-heap-element-lends", 2),
    ] {
        let bin = build(&format!("spec/conformance/core-05/{case}.cp"));
        for n in [256, 512, 1024] {
            let sum = n * (n - 1) / 2;
            let (allocated, copied) = work(&bin, &format!("{n}\n"), &sum.to_string());
            assert_eq!(copied, 0, "{case}, n={n}");
            // Each row grows geometrically. The outer list and I/O have fixed cost.
            assert!(
                allocated <= rows * 2 * n * 8 + 256,
                "{case}, n={n}: allocated {allocated}"
            );
        }
    }
}

#[test]
fn unpacking_map_entries_borrows_each_list() {
    let bin = build("spec/conformance/core-05/map-walk-lends-entry-list.cp");
    for n in [256, 512, 1024] {
        let expected = n * (n / 2);
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected.to_string());
        assert_eq!(copied, 0, "n={n}");
        // Building the two groups is linear. Repeated walks need no buffers.
        assert!(allocated <= 48 * n + 512, "n={n}: allocated {allocated}");
    }
}

#[test]
fn mapping_a_freshly_built_list_keeps_its_buffer() {
    let bin = build("spec/conformance/core-07/map-built-list.cp");
    for n in [128, 256, 512] {
        let expected = format!("{} {}", n * (2 * n - 1), 2 * n + 2);
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn moving_a_row_before_reassignment_transfers_its_buffer() {
    let bin = build("spec/conformance/core-05/move-before-reassignment.cp");
    for n in [1, 32, 256] {
        let expected = format!("{} 0 {n} {}", n + 1, n * (n + 1) / 2);
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn packing_a_finished_row_transfers_its_buffer() {
    let bin = build("spec/conformance/core-07/pack-owned-row.cp");
    for n in [128, 256, 512] {
        let expected = n * (n - 1);
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected.to_string());
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn unpacking_distinct_fields_transfers_both_buffers() {
    let bin = build("spec/conformance/core-07/tuple-field-transfer.cp");
    for n in [128, 256, 512] {
        let expected = n * (2 * n - 1);
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected.to_string());
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn drained_rows_move_on_their_last_read() {
    let bin = build("spec/conformance/core-07/drain-row-transfer.cp");
    for n in [256, 512, 1024] {
        let sum = n * (n - 1) / 2;
        let expected = format!("0 {} {} {sum} {}", n - 1, 2 * sum, n * n);
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn last_owned_yield_transfers_the_buffer() {
    let bin = build("spec/conformance/core-07/owned-row-transfer.cp");
    for n in [256, 512, 1024] {
        let (_, copied) = work(&bin, &format!("{n}\n"), &(2 * n).to_string());
        // The first yield may need a snapshot. The second has no later reader.
        assert!(copied <= 8 * n, "n={n}: copied {copied}");
    }
}

#[test]
fn rewalking_a_generator_borrows_each_row_for_one_turn() {
    let bin = build("spec/conformance/core-05/recipe-lends-row.cp");
    for n in [256, 512, 1024] {
        let expected = (n * n + 1).to_string();
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
        // One growing list, including the capacities it outgrew, plus decimal I/O.
        assert!(allocated <= 2 * n * 8 + 64, "n={n}: allocated {allocated}");
    }
}

#[test]
fn saving_windows_allocates_records_without_copying_the_source() {
    let bin = build("spec/conformance/core-05/saved-window-records.cp");
    for n in [256, 512, 1024] {
        let expected = format!("0 {0} {0}\n{1}", n - 1, n + 1);
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
        // Doubling buffers for the source (including its final growth)
        // and n - 1 view records, plus decimal I/O.
        assert!(allocated <= 144 * n + 256, "n={n}: allocated {allocated}");
    }
}

#[test]
fn augmenting_paths_read_adjacency_rows_in_place() {
    let bin = build("corpus/problems/noi06p4/port.cp");
    // The source has one edge per group. Scanning it after the two
    // stations fill must not copy the entire row at each cursor position.
    for n in [256, 512, 1024] {
        let input = format!("2 {n}\n1 1\n{}", "1 2 1\n".repeat(n));
        let (_, copied) = work(&bin, &input, &(n - 2).to_string());
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn reading_each_piece_does_not_copy_the_source() {
    let bin = build("spec/conformance/core-07/read-pieces.cp");
    for n in [256, 512, 1024] {
        let expected = format!("{} {}", n * (n + 1) / 2, n + 1);
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
        assert!(allocated <= 40 * n, "n={n}: allocated {allocated}");
    }
}

#[test]
fn scalar_reads_of_an_indexed_record_do_not_clone_its_lists() {
    let bin = build("spec/conformance/core-05/indexed-record-read.cp");
    for n in [256, 512, 1024] {
        let expected = 3 * n * (n + 1) / 2;
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected.to_string());
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn printing_rows_does_not_copy_the_matrix() {
    let bin = build("spec/conformance/core-05/print-matrix-rows.cp");
    for n in [16, 32, 64] {
        let expected = (0..n)
            .map(|i| {
                (1..=n)
                    .map(|j| (i * n + j).to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn reading_optional_cells_does_not_copy_the_row() {
    let bin = build("spec/conformance/core-05/indexed-optional-read.cp");
    for n in [256, 512, 1024] {
        let expected = n * (n + 1) / 2;
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected.to_string());
        assert_eq!(copied, 0, "n={n}");
    }
}

#[test]
fn only_the_search_with_a_writing_predicate_needs_a_snapshot() {
    let bin = build("spec/conformance/std-seq/list-search-snapshot.cp");
    for n in [256, 512, 1024] {
        let expected = format!("{} 2 1", n * (n - 1) / 2);
        let (_, copied) = work(&bin, &format!("{n}\n"), &expected);
        assert!(copied <= 8 * n, "n={n}: copied {copied}");
    }
}

#[test]
fn repeated_walks_build_once_per_stable_argument() {
    let bin = build("spec/conformance/core-05/repeated-builder.cp");
    for n in [128usize, 256, 512] {
        let total: usize = (1..=n).map(|a| a * (2 * a + 1)).sum();
        let expected = format!("{total} {} {}", n * (n + 1) / 2, n * (2 * n - 1));
        let (allocated, _) = work(&bin, &format!("{n}\n"), &expected);
        // Two pairs and a singleton per outer iteration, plus formatting.
        assert!(allocated <= 40 * n + 512, "n={n}: allocated {allocated}");
    }
}

#[test]
fn extending_and_resizing_by_one_grow_geometrically() {
    let bin = build("spec/conformance/std-seq/list-incremental-growth.cp");
    for n in [257, 513, 1025] {
        let sum = n * (n - 1) / 2;
        let (allocated, copied) = work(&bin, &format!("{n}\n"), &format!("{sum} {sum} {n}"));
        assert_eq!(copied, 0, "extend must transfer the owned row");
        // Each doubling series allocates fewer than 4n cells, plus n singletons.
        assert!(allocated <= 72 * n + 256, "n={n}: allocated {allocated}");
    }
}

#[test]
fn extending_from_a_tail_borrows_the_source_buffer() {
    let bin = build("spec/conformance/std-seq/seq-u17-slices-are-views-cost.cp");
    let (_, copied) = work(&bin, "", "1999998 3");
    assert_eq!(
        copied, 0,
        "appending three integers must not clone the list"
    );
}

#[test]
fn cloning_uneven_rows_costs_their_total_size() {
    let bin = build("spec/conformance/std-seq/list-clone-uneven.cp");
    for n in [128, 512] {
        let (allocated, _) = work(&bin, &format!("{n}\n"), "7 9 0 0");
        // Two arrays of row headers and two rows of n integers, plus IO.
        assert!(allocated <= 128 * n + 256, "n={n}: allocated {allocated}");
    }
}

#[test]
fn a_global_payload_is_saved_before_its_owner_is_cleared() {
    let bin = build(
        "spec/conformance/core-05/match-payload-outlives-a-fn-writing-its-global-scrutinee.cp",
    );
    let (_, copied) = work(&bin, "", "ab\nnone");
    assert_eq!(copied, 2);
}
