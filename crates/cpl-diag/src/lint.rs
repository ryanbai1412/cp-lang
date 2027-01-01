//! Lint identity and level resolution shared with tools.
use super::Code;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Allow,
    Warn,
    Deny,
}

impl Level {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "allow" => Some(Self::Allow),
            "warn" => Some(Self::Warn),
            "deny" => Some(Self::Deny),
            _ => None,
        }
    }
}

pub struct Rule {
    pub code: Code,
    pub name: &'static str,
    pub group: &'static str,
}

pub const UNKNOWN_LINT: Rule = Rule {
    code: Code("L0001"),
    name: "unknown_lint",
    group: "correctness",
};
pub const VAR_NEVER_REASSIGNED: Rule = Rule {
    code: Code("L0201"),
    name: "var_never_reassigned",
    group: "style",
};
pub const SHADOWS_TOP_LEVEL: Rule = Rule {
    code: Code("L0203"),
    name: "shadows_top_level",
    group: "style",
};
pub const REDUNDANT_ARG_NAME: Rule = Rule {
    code: Code("L0209"),
    name: "redundant_arg_name",
    group: "style",
};
pub const IS_IN_COND_HEADER: Rule = Rule {
    code: Code("L0207"),
    name: "is_in_cond_header",
    group: "style",
};
pub const FLOAT_EQUALITY: Rule = Rule {
    code: Code("L0301"),
    name: "float_equality",
    group: "correctness",
};
pub const DISCARDED_RESULT: Rule = Rule {
    code: Code("L0502"),
    name: "discarded_result",
    group: "idiom",
};
pub const REPEATED_LITERAL: Rule = Rule {
    code: Code("L0506"),
    name: "repeated_literal",
    group: "idiom",
};
pub const SAME_PLACE_READ_WRITE: Rule = Rule {
    code: Code("L0601"),
    name: "same_place_read_write",
    group: "correctness",
};
pub const CHAIN_WALKED_TWICE: Rule = Rule {
    code: Code("L0602"),
    name: "chain_walked_twice",
    group: "perf",
};
pub const MAP_RECOMPUTED: Rule = Rule {
    code: Code("L0603"),
    name: "map_recomputed",
    group: "perf",
};
pub const MUT_GENERATOR_REWALKED: Rule = Rule {
    code: Code("L0604"),
    name: "mut_generator_rewalked",
    group: "perf",
};
pub const FREE_FOLD: Rule = Rule {
    code: Code("L0509"),
    name: "free_fold",
    group: "idiom",
};
pub const REDUNDANT_PRELUDE_IMPORT: Rule = Rule {
    code: Code("L0208"),
    name: "redundant_prelude_import",
    group: "style",
};
pub const NONE_CHECK_UNWRAP: Rule = Rule {
    code: Code("L0508"),
    name: "none_check_unwrap",
    group: "idiom",
};
pub const UNREAD_FIELD: Rule = Rule {
    code: Code("L0202"),
    name: "unread_field",
    group: "style",
};
pub const LITERAL_SLICE_INDEX: Rule = Rule {
    code: crate::codes::LITERAL_SLICE_INDEX,
    name: "literal_slice_index",
    group: "correctness",
};
pub const INDEX_ONLY_LOOP: Rule = Rule {
    code: Code("L0505"),
    name: "index_only_loop",
    group: "idiom",
};
pub const LOOP_REDUCTION: Rule = Rule {
    code: Code("L0504"),
    name: "loop_reduction",
    group: "idiom",
};
pub const PUSH_LOOP: Rule = Rule {
    code: Code("L0507"),
    name: "push_loop",
    group: "idiom",
};
pub const MISSING_PARENS: Rule = Rule {
    code: crate::codes::PARENS_MEAN_WORK,
    name: "missing_parens",
    group: "style",
};
pub const PARENS_ON_O1: Rule = Rule {
    code: crate::codes::PARENS_MEAN_WORK,
    name: "parens_on_o1",
    group: "style",
};
pub const BUILT: &[Rule] = &[
    MISSING_PARENS,
    PARENS_ON_O1,
    LOOP_REDUCTION,
    PUSH_LOOP,
    INDEX_ONLY_LOOP,
    LITERAL_SLICE_INDEX,
    UNREAD_FIELD,
    NONE_CHECK_UNWRAP,
    REDUNDANT_PRELUDE_IMPORT,
    FREE_FOLD,
    SAME_PLACE_READ_WRITE,
    CHAIN_WALKED_TWICE,
    MAP_RECOMPUTED,
    MUT_GENERATOR_REWALKED,
    UNKNOWN_LINT,
    VAR_NEVER_REASSIGNED,
    SHADOWS_TOP_LEVEL,
    IS_IN_COND_HEADER,
    REDUNDANT_ARG_NAME,
    FLOAT_EQUALITY,
    REPEATED_LITERAL,
    DISCARDED_RESULT,
];

/// A project may configure a published lint before its checker ships.
/// The catalogue test compares this list with both sets of lint manifests.
pub const NAMES: &[&str] = &[
    "adjacent_by_index",
    "always_true_bounds_check",
    "argsort_loop",
    "binom_by_hand",
    "bool_ternary_print",
    "ceil_div_formula",
    "chain_walked_twice",
    "char_offset_index",
    "chmin_chmax_if",
    "coalesce_test_then_unwrap",
    "components_by_dfs",
    "compound_self_ref",
    "contains_then_add",
    "copy_comprehension",
    "copy_sort_writeback",
    "count_until",
    "counter_by_map",
    "cross_by_hand",
    "cycle_by_colors",
    "depth_by_hand",
    "diff_by_hand",
    "discarded_result",
    "domain_empty_first_last",
    "domain_keyed_map",
    "domain_spelling",
    "dx_dy_arrays",
    "fact_tables_by_hand",
    "fermat_inverse",
    "float_equality",
    "float_sqrt_for_int",
    "found_flag_pair",
    "free_fold",
    "grid_bounds_check",
    "grid_neighbour_step",
    "group_into_map",
    "hand_rolled_answer_search",
    "hand_rolled_binary_lifting",
    "hand_rolled_dsu",
    "hand_rolled_gcd",
    "hand_rolled_pow",
    "hand_rolled_prefix_sum",
    "hand_rolled_range_tree",
    "hand_rolled_sieve",
    "hand_rolled_string_algo",
    "index_only_loop",
    "int_div_possible_zero",
    "int_overflow_at_bounds",
    "int_shift_overflow_at_bounds",
    "int_vertex_ids",
    "interval_dp_by_length",
    "inversions_by_fenwick",
    "is_in_cond_header",
    "last_via_len",
    "lca_by_hand",
    "literal_slice_index",
    "loop_argmax",
    "loop_invariant_mod_div",
    "loop_reduction",
    "manual_adjacency_list",
    "manual_bit_test",
    "manual_digit_loop",
    "manual_heap_drain",
    "manual_mex",
    "manual_mod_reduce",
    "manual_pair_loop",
    "manual_starts_with",
    "map_as_multiset",
    "map_contains_then_index",
    "map_recomputed",
    "memo_by_hand",
    "memo_key_space",
    "missing_parens",
    "monotone_stack_by_hand",
    "mut_generator_rewalked",
    "mut_param_unused",
    "neg_mod_fixup",
    "negated_heap",
    "nested_list_grid",
    "none_check_unwrap",
    "noop_mod_reduce",
    "padding",
    "palindrome_by_hand",
    "parens_on_o1",
    "peek_then_pop",
    "pop_min_loop",
    "position_arithmetic",
    "push_loop",
    "push_pop_pair",
    "query_index_shift",
    "queue_head_index",
    "read_loop",
    "redundant_arg_name",
    "redundant_prelude_import",
    "repeated_literal",
    "reverse_index",
    "reversed_range_literal",
    "runs_by_hand",
    "same_place_read_write",
    "search_loop",
    "sentinel_scalar",
    "sentinel_table",
    "shadows_top_level",
    "sliding_min_by_hand",
    "sliding_sum_by_hand",
    "small_to_large_by_hand",
    "sort_desc_by_negation",
    "sort_for_extreme",
    "split_range_check",
    "stale_entry_skip",
    "state_above_multitest",
    "submask_loop",
    "subset_masks_by_hand",
    "symmetric_write",
    "ternary_search_by_hand",
    "test_count_loop",
    "tree_order",
    "trial_division",
    "tuple_points",
    "unknown_lint",
    "unproven_list_index",
    "unreachable_code",
    "unread_field",
    "unused_binding",
    "unwrap_on_possibly_empty",
    "var_never_reassigned",
    "while_not_empty_pop",
    "wide_array",
];

pub const GROUPS: &[&str] = &["correctness", "idiom", "pedantic", "perf", "style"];
