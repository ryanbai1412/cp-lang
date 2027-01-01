//! Habits from other languages, as data. Each row is a foreign spelling the
//! front end meets, the help it gives, and a mistake program that shows it:
//! `crates/cpl-cases-bin/tests/habits.rs` runs every row, so a row's help is
//! seen where its mistake is written and `cpl fix` leaves the mistake
//! checking, unless the row says why no one edit is right.

use crate::{codes, Code};
use std::fmt::Display;

/// Where the foreign spelling stands: called, `stoi(s)`; as a value, `True`;
/// or a shape the front end recognises, `for (int i = 0; i < n; i++)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Call,
    Value,
    Shape,
}

/// One foreign habit. Its mistake program is
/// `crates/cpl-cases-bin/tests/habits/<key>.cp`, the error's line marked `// <- here`.
#[derive(Debug)]
pub struct Habit {
    pub key: &'static str,
    pub kind: Kind,
    /// The spellings that call for this help: `stoi`, `atoi`, `int`.
    pub names: &'static [&'static str],
    /// Where the habit comes from: `C++`, `Python`.
    pub lang: &'static str,
    pub code: Code,
    /// The help, or for a shape its help or fix title, with `{}` holes.
    pub help: &'static str,
    /// What `cpl fix` writes for the name, when one word replaces it.
    pub fix: &'static str,
    /// Why `cpl fix` can't mend the mistake, or empty when it does.
    pub no_fix: &'static str,
}

impl Habit {
    /// The help with its `{}` holes filled by `args` in order; `{{` and `}}` are braces.
    pub fn say(&self, args: &[&dyn Display]) -> String {
        crate::msgs::fill(self.help, args)
    }
}

/// The habit the unknown name `name`, written as `kind`, is, if any.
pub fn find(kind: Kind, name: &str) -> Option<&'static Habit> {
    HABITS
        .iter()
        .find(|h| h.kind == kind && h.names.contains(&name))
}

/// The help for the unknown name `name` written as `kind`, if it is a habit.
pub fn help(kind: Kind, name: &str) -> Option<&'static str> {
    find(kind, name).map(|h| h.help)
}

/// A shape the front end recognises, `for (int i = 0; i < n; i++)`: a [`Habit`] with no
/// names, language or one-word fix, kept apart so each of the many shape rows holds only
/// what it uses. Its mistake program is `crates/cpl-cases-bin/tests/habits/<key>.cp`.
#[derive(Debug)]
pub struct Shape {
    pub key: &'static str,
    pub code: Code,
    /// The help or fix title, with `{}` holes.
    pub help: &'static str,
    /// Why `cpl fix` can't mend the mistake, or empty when it does.
    pub no_fix: &'static str,
}

impl Shape {
    /// The help with its `{}` holes filled by `args` in order; `{{` and `}}` are braces.
    pub fn say(&self, args: &[&dyn Display]) -> String {
        crate::msgs::fill(self.help, args)
    }
}

/// One row as the tests walk it, named or shape alike.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub key: &'static str,
    pub kind: Kind,
    pub names: &'static [&'static str],
    pub lang: &'static str,
    pub code: Code,
    pub help: &'static str,
    pub fix: &'static str,
    pub no_fix: &'static str,
}

/// Every row: the named ones, then the shapes.
pub fn all() -> impl Iterator<Item = Row> {
    let named = HABITS.iter().map(|h| Row {
        key: h.key,
        kind: h.kind,
        names: h.names,
        lang: h.lang,
        code: h.code,
        help: h.help,
        fix: h.fix,
        no_fix: h.no_fix,
    });
    named.chain(SHAPES.iter().map(|s| Row {
        key: s.key,
        kind: Kind::Shape,
        names: &[],
        lang: "",
        code: s.code,
        help: s.help,
        fix: "",
        no_fix: s.no_fix,
    }))
}

const fn call(
    key: &'static str,
    names: &'static [&'static str],
    lang: &'static str,
    help: &'static str,
    no_fix: &'static str,
) -> Habit {
    Habit {
        key,
        kind: Kind::Call,
        names,
        lang,
        code: codes::UNRESOLVED_NAME,
        help,
        fix: "",
        no_fix,
    }
}

const fn value(
    key: &'static str,
    names: &'static [&'static str],
    lang: &'static str,
    help: &'static str,
    fix: &'static str,
) -> Habit {
    Habit {
        kind: Kind::Value,
        fix,
        ..call(key, names, lang, help, "")
    }
}

const fn shape(key: &'static str, code: Code, help: &'static str, no_fix: &'static str) -> Shape {
    Shape {
        key,
        code,
        help,
        no_fix,
    }
}

const ARGS_VARY: &str = "the call's arguments are another language's, so no one rewrite fits";

pub const HABITS: &[Habit] = &[
    call(
        "str",
        &["str", "to_string", "toString"],
        "C++/Python/Java",
        "make a string by interpolation: `\"{x}\"`",
        ARGS_VARY,
    ),
    call(
        "int",
        &["int", "stoi", "atoi", "parseInt"],
        "Python/C++/Java",
        "read a number from a string with `s.parse<Int>()!`",
        ARGS_VARY,
    ),
    call(
        "float",
        &["float", "stod", "parseFloat"],
        "Python/C++/Java",
        "read a number from a string with `s.parse<F64>()!`",
        ARGS_VARY,
    ),
    call(
        "input",
        READS_INPUT,
        "Python/C/C++",
        "read the input with `read`: `let n: Int = read()`",
        "a read is a declaration with its type, which the call doesn't say",
    ),
    call(
        "cout",
        &["cout", "printf", "puts"],
        "C/C++",
        "write the output with `print`: `print(a, b)`",
        "a format string or stream has no one `print` it maps to",
    ),
    call(
        "max_element",
        &["max_element", "min_element"],
        "C++",
        "a list's largest and smallest values are `a.max()!` and `a.min()!`",
        "C++ takes an iterator pair and returns an iterator",
    ),
    call(
        "accumulate",
        &["accumulate"],
        "C++",
        "a list's sum is `a.sum()`",
        "C++ takes an iterator pair and a start value",
    ),
    call(
        "builtin_popcount",
        &["__builtin_popcount", "__builtin_popcountll"],
        "C++",
        "the 1 bits are counted with `popcount(x)`",
        ARGS_VARY,
    ),
    call(
        "lower_bound",
        &["lower_bound", "upper_bound", "bisect_left", "bisect_right"],
        "C++/Python",
        "a sorted list is searched with `a.first_ge(x)` and `a.first_gt(x)`: the index, or `None` past the end",
        "the result is an index, where C++'s is an iterator",
    ),
    call(
        "memset",
        &["memset"],
        "C/C++",
        "a list is filled with its `fill`: `a.fill(0)`",
        "`memset`'s byte count has no meaning here",
    ),
    call(
        "make_pair",
        &["make_pair", "make_tuple"],
        "C++",
        "a tuple is written in parentheses: `(a, b)`",
        ARGS_VARY,
    ),
    call(
        "endl",
        &["endl"],
        "C++",
        "`print` ends the line itself: `print(a, b)` writes `a b` and a newline",
        "`endl` as a value has nothing to become",
    ),
    Habit { fix: "Int", ..call(
        "ord",
        &["ord"],
        "Python",
        "a character's code is `Int(c)`",
        "",
    ) },
    Habit { fix: "F64", ..call(
        "float_conversion",
        &["Float", "Double", "double"],
        "Python/Java/C++",
        "a conversion is named by its type: `F64(x)`",
        "",
    ) },
    Habit { fix: "Char", ..call(
        "chr",
        &["chr"],
        "Python",
        "the character with code `i` is `Char(i)`",
        "",
    ) },
    call(
        "dict",
        &["dict"],
        "Python",
        "an empty map is `Map<K, V>()`, or `[:]` where its type is known",
        "a map's key and value types aren't in the call",
    ),
    call(
        "sys",
        &["sys"],
        "Python",
        "CP Lang has no `sys`: `read()` is already fast, so remove the `sys` line",
        "the line goes with what reads it, which is the user's call",
    ),
    call(
        "math",
        &["math", "Math"],
        "Python/Java",
        "math functions are methods here: `x.sqrt`, `x.abs`, `x.isqrt`",
        "not every math function has a method of the same name",
    ),
    call("heap", &["heapq"], "Python", "a heap is std's `Heap`, not a list: `var h: Heap<Int> = Heap()` (`use std.heap.{{Heap}}`), then `h.push(x)` and `h.pop()!`", "a list becomes a `Heap` where it is declared, another line than the call"),
    value("true", &["True", "TRUE"], "Python/C", "CP Lang spells it `true`", "true"),
    value("false", &["False", "FALSE"], "Python/C", "CP Lang spells it `false`", "false"),
    value("pass", &["pass"], "Python", "use `()` for an empty branch, as in `if done: ()`", "()"),
    value("null", &["null", "nil", "none", "NULL", "nullptr"], "C/C++/Java/Go/Python", "CP Lang spells it `None`", "None"),
    value("int_max", &["INT_MAX", "LLONG_MAX", "LONG_MAX"], "C/C++", "CP Lang spells it `inf`", "inf"),
    value("int_min", &["INT_MIN", "LLONG_MIN", "LONG_MIN"], "C/C++", "CP Lang spells it `-inf`", "-inf"),
];

pub static ARROW_LAMBDA: Shape = shape(
    "arrow_lambda",
    codes::EXPECTED_TOKEN,
    "`->` names a fn's return type; a lambda's body follows `=>`",
    "",
);
pub static WRITE: Shape = shape("write", codes::PARENS_MEAN_WORK, "write `{}`", "");
pub static BAD_OPERANDS_2: Shape = shape(
    "bad_operands_2",
    codes::BAD_OPERANDS,
    "put the value in the string: `\"{{x}}\"`",
    "which value goes where in the string is the writer's call",
);
pub static BAD_OPERANDS_3: Shape = shape(
    "bad_operands_3",
    codes::BAD_OPERANDS,
    "two Bools differ by `!=`",
    "",
);
pub static CHANGES: Shape = shape(
    "changes",
    codes::REMOVED_SYNTAX,
    "write `mut {}`: the fn gets the variable itself",
    "",
);
pub static CHAR_LITERAL_FIX: Shape = shape(
    "char_literal_fix",
    codes::TYPE_MISMATCH,
    "a character is written in single quotes: `{}`",
    "",
);
pub static CMP_TOKEN: Shape = shape(
    "cmp_token",
    codes::UNEXPECTED_TOKEN,
    "write `not in` instead of `!in`",
    "",
);
pub static CMP_TOKEN_2: Shape = shape(
    "cmp_token_2",
    codes::UNEXPECTED_TOKEN,
    "replace with `not `",
    "",
);
pub static CMP_TOKEN_3: Shape = shape(
    "cmp_token_3",
    codes::UNEXPECTED_TOKEN,
    "write `x {} None`; values are compared, there is no identity",
    "",
);
pub static COLON_RETURN_TYPE: Shape = shape(
    "colon_return_type",
    codes::EXPECTED_TOKEN,
    "the `:` becomes `->`: `-> {}`",
    "",
);
pub static CPP_NPOS: Shape = shape(
    "cpp_npos",
    codes::REMOVED_SYNTAX,
    "compare with `None`: `s.find(t) != None`, or write `t in s`",
    "",
);
pub static C_ADDRESS: Shape = shape(
    "c_address",
    codes::REMOVED_SYNTAX,
    "drop the `&`; a fn that changes an argument takes it as `mut x`",
    "",
);
pub static C_AUTO: Shape = shape("c_auto", codes::REMOVED_SYNTAX, "`let x = 0` for a value that stays, `var x = 0` for one that changes; the type comes from the value", "");
pub static C_CASE: Shape = shape(
    "c_case",
    codes::REMOVED_SYNTAX,
    "write the pattern itself: `{}`",
    "",
);
pub static C_CASE_2: Shape = shape("c_case_2", codes::UNKNOWN_CHAR, "remove `{}`", "");
pub static C_COUNTDOWN_REPORT: Shape = shape(
    "c_countdown_report",
    codes::REMOVED_SYNTAX,
    "loop over a range: `for _ in 0..{}:`",
    "",
);
pub static C_COUNTDOWN_REPORT_2: Shape = shape(
    "c_countdown_report_2",
    codes::REMOVED_SYNTAX,
    "the body reads `{}`: write `while {} > 0:` and start the body with `{} -= 1`",
    "the body reads the counter, so how it counts down is the writer's call",
);
pub static C_DECL_ERROR: Shape = shape(
    "c_decl_error",
    codes::REMOVED_SYNTAX,
    "`let x: Int = 0` for a value that stays, `var x: Int = 0` for one that changes",
    "",
);
pub static C_DEREF: Shape = shape("c_deref", codes::REMOVED_SYNTAX, "drop the `*`", "");
pub static C_FOR: Shape = shape(
    "c_for",
    codes::REMOVED_SYNTAX,
    "loop over a range: `for i in 0..n:`",
    "",
);
pub static C_FOR_2: Shape = shape("c_for_2", codes::REMOVED_SYNTAX, "loop over the range", "");
pub static C_RANGE_FOR: Shape = shape(
    "c_range_for",
    codes::REMOVED_SYNTAX,
    "write `for {} in {}:`",
    "",
);
pub static C_RANGE_FOR_2: Shape = shape("c_range_for_2", codes::REMOVED_SYNTAX, "loop over it", "");
pub static C_RANGE_FOR_3: Shape = shape("c_range_for_3", codes::REMOVED_SYNTAX, "the loop variable is a copy, so change the list through its indexes: `for i in 0..{}.len: {}[i] += 1`", "each use of the item in the body becomes an index; which uses change the list is the writer's call");
pub static C_TERNARY: Shape = shape(
    "c_ternary",
    codes::REMOVED_SYNTAX,
    "write `if c: a else: b`",
    "",
);
pub static C_TERNARY_2: Shape = shape(
    "c_ternary_2",
    codes::REMOVED_SYNTAX,
    "write it as an inline `if`",
    "",
);
pub static EMPTY_BRACES: Shape = shape(
    "empty_braces",
    codes::TYPE_MISMATCH,
    "an empty {} is `{}`",
    "",
);
pub static EMPTY_TYPE_ARGS: Shape = shape(
    "empty_type_args",
    codes::REMOVED_SYNTAX,
    "leave the `<>` off: CP Lang infers type arguments",
    "",
);
pub static EMPTY_TYPE_ARGS_2: Shape = shape(
    "empty_type_args_2",
    codes::REMOVED_SYNTAX,
    "remove `<>`",
    "",
);
pub static ENUM_TAGS: Shape = shape(
    "enum_tags",
    codes::REMOVED_SYNTAX,
    "write `enum {} = {}`",
    "each tag moves onto its own variant, a rewrite of the whole declaration",
);
pub static FOREIGN_NEW: Shape = shape(
    "foreign_new",
    codes::REMOVED_SYNTAX,
    "drop `new`: `{}(...)`",
    "",
);
pub static FOREIGN_NEW_2: Shape = shape("foreign_new_2", codes::REMOVED_SYNTAX, "drop `new`", "");
pub static FOREIGN_STEP: Shape = shape(
    "foreign_step",
    codes::EXPECTED_TOKEN,
    "write `0..10 by 2`",
    "",
);
pub static FOREIGN_THEN: Shape = shape(
    "foreign_then",
    codes::EXPECTED_TOKEN,
    "the condition stays; `{}` becomes `:`",
    "",
);
pub static FOR_OF: Shape = shape(
    "for_of",
    codes::EXPECTED_TOKEN,
    "replace `of` with `in`",
    "",
);
pub static F_STRING_PREFIX: Shape = shape(
    "f_string_prefix",
    codes::EXPECTED_TOKEN,
    "write `\"n = {{n}}\"`",
    "",
);
pub static F_STRING_PREFIX_2: Shape = shape(
    "f_string_prefix_2",
    codes::EXPECTED_TOKEN,
    "remove the `f`",
    "",
);
pub static INDEX_ITEM: Shape = shape(
    "index_item",
    codes::EXPECTED_TOKEN,
    "write `xs[a..b]`; `xs[a..]` and `xs[..b]` leave out an end",
    "",
);
pub static INDEX_ITEM_2: Shape = shape(
    "index_item_2",
    codes::EXPECTED_TOKEN,
    "replace `:` with `..`",
    "",
);
pub static KEYED_FIND: Shape = shape(
    "keyed_find",
    codes::UNKNOWN_FIELD,
    "CP Lang has no iterators: write `{}`",
    "",
);
pub static KEYWORD_ARG: Shape = shape(
    "keyword_arg",
    codes::EXPECTED_TOKEN,
    "write `name: value`, as in `print(xs, sep: \", \")`",
    "",
);
pub static LIST_IN: Shape = shape("list_in", codes::MISSING_IMPL, "`in` is for sets, maps and ranges, where it is fast; a list or other sequence is scanned in O(n) with `xs.contains(x)` or `xs.any(y => y == x)`", "");
pub static LIST_IN_2: Shape = shape(
    "list_in_2",
    codes::MISSING_IMPL,
    "scan the sequence: `{}`",
    "",
);
pub static LIST_PATTERN: Shape = shape(
    "list_pattern",
    codes::EXPECTED_PATTERN,
    "index it, `let a = xs[0]`, or unpack a tuple: `let (a, b) = (xs[0], xs[1])`",
    "indexing and a tuple are both right; the writer picks",
);
/// C's type words, and the type a C cast to them converts with: `(long long)n` is `Int(n)`
/// (`c_cast_int`), `(double)x` is `F64(x)` (`c_cast_float`).
pub static C_CASTS: [(&[&str], &str, &Shape); 2] = [
    (
        &[
            "int", "long", "ll", "unsigned", "signed", "short", "size_t", "int64_t", "i64", "lld",
        ],
        "Int",
        &C_CAST_INT,
    ),
    (&["double", "float", "ld"], "F64", &C_CAST_FLOAT),
];

/// C++'s type words written where `let` goes: `auto x = 0`, `int x = 0` (`c_auto`).
pub static C_DECL_WORDS: [&str; 7] = ["auto", "int", "long", "double", "bool", "string", "char"];

/// Other languages' word for `in` in a `for` header: `for x of xs` (`for_of`).
pub static IN_WORDS: [&str; 1] = ["of"];

/// Rust's print macros, and whether each ends the line as `print` does: `println!("{} {}", a,
/// b)` is `print(a, b)` (`rust_print`).
pub static PRINT_MACROS: [(&str, bool); 3] =
    [("println", true), ("print", false), ("eprintln", false)];

/// Prefixes other languages put on a string literal: Python's `f"{n}"` (`f_string_prefix`).
pub static STRING_PREFIXES: [&str; 1] = ["f"];

/// Other languages' word ending an `if` or `while` header where CP Lang writes `:`: `if c then`
/// (`foreign_then`).
pub static HEADER_WORDS: [&str; 1] = ["then"];

/// Other languages' word for a range's stride, CP Lang's `by`: `0..10 step 2` (`foreign_step`).
pub static STEP_WORDS: [&str; 1] = ["step"];

/// Other languages' word before a constructor call: `new P(x: 1)` (`foreign_new`).
pub static NEW_WORDS: [&str; 1] = ["new"];

/// Other languages' word before a `match` arm's pattern: C's `case 1:` (`c_case`).
pub static CASE_WORDS: [&str; 1] = ["case"];
pub static NPOS_WORDS: [&str; 1] = ["npos"];
pub static FORMAT_WORDS: [&str; 1] = ["format"];
/// C's declaration with no value, `string w;` (`c_decl_error`): the type word and the CP Lang
/// type it declares, and the stream a declare-then-read line reads from, `cin >> w;`.
pub static C_DECL_TYPES: [(&str, &str); 6] = [
    ("int", "Int"),
    ("long", "Int"),
    ("double", "F64"),
    ("bool", "Bool"),
    ("string", "Str"),
    ("char", "Char"),
];
pub static CIN_WORDS: [&str; 1] = ["cin"];
/// Python's line read converted per word, `map(int, input().split())` (`tuple_assign`): the
/// call's word, then a type word from [`C_CASTS`].
pub static SPLIT_READS: [&str; 1] = ["map"];

/// The fn that prints a list's items with spaces between, so Python's `print(*a)` is
/// `print(a)` (`python_splat`).
pub static PRINTS_ITEMS: &str = "print";

/// C++ pair's part names, in order: `p.first` is a tuple's `.0` (`member_advice_3`).
pub static PAIR_PARTS: [&str; 2] = ["first", "second"];
pub static MEMBER_ADVICE_3: Shape = shape(
    "member_advice_3",
    codes::UNKNOWN_FIELD,
    "the parts of this tuple are `.0` to `.{}`",
    "",
);
pub static MEMBER_ADVICE_4: Shape = shape(
    "member_advice_4",
    codes::UNKNOWN_FIELD,
    "change to `.{}`",
    "",
);
pub static MEMBER_FOR_CALL_2: Shape = shape("member_for_call_2", codes::UNRESOLVED_NAME, "CP Lang reads numbers by token, not by line: `let (n, m): (Int, Int) = read()` reads two, `read<[n]Int>()` reads n of them", "a line read becomes token reads whose types the call doesn't say");
pub static NO_OPERATOR_IMPL_2: Shape = shape(
    "no_operator_impl_2",
    codes::TYPE_MISMATCH,
    "call the method with `()` where `{}` is made",
    "the `()` goes where the method is made, another line than the error",
);
pub static NO_OPERATOR_IMPL_3: Shape = shape(
    "no_operator_impl_3",
    codes::MISSING_IMPL,
    "write `impl {}<{}> for {}` to define `{} {} {}`",
    "the impl's body is the writer's to write",
);
pub static OLD_OPTIONAL_SPELLING: Shape = shape(
    "old_optional_spelling",
    codes::REMOVED_SYNTAX,
    "optionals are `Some(x)` and `None`; `cpl migrate` rewrites every `{}` in a folder",
    "",
);
pub static PAREN_FOR: Shape = shape(
    "paren_for",
    codes::REMOVED_SYNTAX,
    "write `for x in xs:`",
    "",
);
pub static PYTHON_SPLAT: Shape = shape(
    "python_splat",
    codes::REMOVED_SYNTAX,
    "`print(a)` prints a list's items separated by spaces",
    "",
);
pub static PYTHON_SPLAT_2: Shape = shape(
    "python_splat_2",
    codes::REMOVED_SYNTAX,
    "pass the list itself, or its items one by one",
    ARGS_VARY,
);
pub static PYTHON_TERNARY: Shape = shape(
    "python_ternary",
    codes::REMOVED_SYNTAX,
    "an inline `if` takes `:` after the condition and after `else`",
    "",
);
pub static REVERSED_SLICE: Shape = shape(
    "reversed_slice",
    codes::EXPECTED_TOKEN,
    "`xs.rev` is the reversed view; `List(xs.rev)` copies it",
    "",
);
pub static REVERSE_VIEW_HELP: Shape = shape(
    "reverse_view_help",
    codes::LITERAL_SLICE_INDEX,
    "{}, or {}",
    "",
);
pub static RUST_CLOSURE: Shape = shape(
    "rust_closure",
    codes::EXPECTED_TOKEN,
    "write `x => x * 2`, or `(a, b) => a + b`",
    "",
);
pub static RUST_PRINT: Shape = shape(
    "rust_print",
    codes::EXPECTED_TOKEN,
    "`print(a, b)` writes its values with spaces between, then a newline; `\"{{x}}\"` interpolates",
    "",
);
pub static RUST_REPEAT: Shape = shape(
    "rust_repeat",
    codes::REMOVED_SYNTAX,
    "write `[n].filled(x)`, a list of `n` copies of `x`",
    "",
);
pub static STATEMENT_END_HELP: Shape = shape(
    "statement_end_help",
    codes::UNEXPECTED_TOKEN,
    "statements end at the end of the line; `;` is only used inside `{{ ... }}`",
    "",
);
pub static STATEMENT_END_HELP_2: Shape = shape(
    "statement_end_help_2",
    codes::UNEXPECTED_TOKEN,
    "remove `;`",
    "",
);
pub static SUM: Shape = shape(
    "sum",
    codes::PARENS_MEAN_WORK,
    "write `{}()`: `()` marks a call that does work",
    "",
);
pub static SUM_2: Shape = shape("sum_2", codes::PARENS_MEAN_WORK, "write `{}()`", "");
/// C's `&a` given to a `var` parameter: the value moves in.
pub const VAR_ADDRESS: &str = "drop the `&`: a `var` parameter takes the value, which moves in";
pub static C_ADDRESS_2: Shape = shape("c_address_2", codes::REMOVED_SYNTAX, "drop the `&`", "");
pub static UNDECLARED_RETURN: Shape = shape(
    "undeclared_return",
    codes::TYPE_MISMATCH,
    "a fn without `-> T` gives nothing: add `-> {}`",
    "",
);
pub static UNKNOWN_MEMBER_10: Shape = shape(
    "unknown_member_10",
    codes::UNKNOWN_FIELD,
    "its methods are {}",
    "the methods listed are choices, not one edit",
);
/// Other languages' emptiness tests, and the member a size is read by: `b.is_empty` on a type
/// with a `len` and no such member is `b.len == 0` (`unknown_member_4`).
pub static EMPTY_BY_LEN: (&[&str], &str) = (&["is_empty", "empty"], "len");
/// The test true where `test`, a lambda or a fn's name, is false: what turns a
/// `partition_point` test into the one a search for where a test turns true takes.
pub fn flipped_test(test: &str) -> String {
    match test.split_once("=>") {
        Some((params, body)) => crate::msgs::fill("{}=> not ({})", &[&params, &body.trim()]),
        None => crate::msgs::fill("x => not {}(x)", &[&test]),
    }
}

/// The calls that read the input in other languages, the `input` row's names.
pub const READS_INPUT: &[&str] = &["input", "cin", "scanf"];

/// C++'s calls for a key's iterator and the end it is compared with, `st.find(x) != st.end()`.
pub static KEYED_FIND_CALLS: (&[&str], &[&str]) = (&["find"], &["end"]);

/// The test that key `k` is in `m`, or with `absent` that it is not.
pub fn keyed_find(k: &str, m: &str, absent: bool) -> String {
    match absent {
        false => keyed_count(k, m),
        true => crate::msgs::fill("{} not in {}", &[&k, &m]),
    }
}

/// C++'s call that counts a key's copies, which a keyed collection tests with `in`.
pub static KEYED_COUNT_CALL: &[&str] = &["count"];

/// The test that key `k` is in `m`.
pub fn keyed_count(k: &str, m: &str) -> String {
    crate::msgs::fill("{} in {}", &[&k, &m])
}

/// What Python's empty dict is called, for the map role's struct an untyped `{}` stands for.
pub static EMPTY_DICT_KIND: &str = "map";

/// A receiver's members listed for one it lacks: ten at most, then how many more.
pub fn listed(names: &[&str]) -> Option<String> {
    const SHOWN: usize = 10;
    let list: Vec<String> = names.iter().take(SHOWN).map(|n| format!("`{n}`")).collect();
    match names.len().saturating_sub(SHOWN) {
        _ if list.is_empty() => None,
        0 => Some(list.join(", ")),
        n => Some(format!("{} and {n} more", list.join(", "))),
    }
}

/// C++'s call for an iterator at a sequence's start, and the index it stands for in a list.
pub static ITERATOR_START: (&[&str], &str) = (&["begin"], "0");

/// The test that every character of a string passes `test`, a `Char`'s getter.
pub fn str_test(s: &str, test: &str) -> String {
    crate::msgs::fill("{}.all(c => c.{})", &[&s, &test])
}

/// C++'s call that adds a key to a map only when the key isn't there yet.
pub static MAP_INSERT_CALL: &[&str] = &["insert"];

/// The statement that sets `m`'s key `k` to `v` when `k` isn't there yet.
pub fn map_insert(m: &str, k: &str, v: &str) -> String {
    crate::msgs::fill("if {} not in {}: {}[{}] = {}", &[&k, &m, &m, &k, &v])
}

/// Another language's call for a float's text with so many digits after the point.
pub static FLOAT_TEXT_CALL: &[&str] = &["toFixed"];

/// The interpolation that writes `x` with `digits` digits after the point.
pub fn float_text(x: &str, digits: &str) -> String {
    crate::msgs::fill("\"{{{}:.{}}}\"", &[&x, &digits])
}

/// Another language's call for a value's first position, and the member holding the positions.
pub static INDEX_OF_CALL: (&[&str], &str) = (&["index", "indexOf"], "keys");

/// The call that finds `x`'s first position in `recv`.
pub fn index_of_call(recv: &str, x: &str) -> String {
    crate::msgs::fill("{}.keys.find(i => {}[i] == {})!", &[&recv, &recv, &x])
}
pub static UNKNOWN_MEMBER_4: Shape = shape(
    "unknown_member_4",
    codes::UNKNOWN_FIELD,
    "a {} is empty when its `len` is 0",
    "",
);
pub static UNKNOWN_MEMBER_5: Shape = shape(
    "unknown_member_5",
    codes::UNKNOWN_FIELD,
    "write `len == 0`",
    "",
);
pub static UNKNOWN_MEMBER_9: Shape = shape(
    "unknown_member_9",
    codes::UNKNOWN_FIELD,
    "its fields are {}",
    "the fields listed are choices, not one edit",
);
pub static TUPLE_PARTS: Shape = shape(
    "tuple_parts",
    codes::UNKNOWN_FIELD,
    "the parts of a tuple have numbers, not names: `.0` to `.{}`",
    "which part was meant is the writer's choice",
);
pub static WITHOUT: Shape = shape("without", codes::TYPE_MISMATCH, "add `-> {}`", "");
pub static LITERAL: Shape = shape("literal", codes::VALUE_NAME_CASE, "make it a `const`", "");
pub static INDEX_OF: Shape = shape(
    "index_of",
    codes::UNKNOWN_FIELD,
    "a value's first position is `find` on the keys, `None` when it isn't there: `{}`",
    "",
);
pub static PARTITION_POINT: Shape = shape("partition_point", codes::UNKNOWN_FIELD, "`partition_point` is where its test turns false; `bsearch` takes the test that turns true there: `{}`", "");
pub static STR_TEST: Shape = shape(
    "str_test",
    codes::UNKNOWN_FIELD,
    "`{}` tests a `Char`; a string tests every character with `all`: `{}`",
    "",
);
pub static BY_TWIN: Shape = shape(
    "by_twin",
    codes::UNRESOLVED_NAME,
    "write `{}(by: ..)`",
    "the sequence becomes the receiver, so the arguments move, which the name alone can't write",
);
/// The suffix another language's keyed twin of a fn carries, and the label CP Lang gives the key.
pub static BY_TWIN_SUFFIX: (&str, &str) = ("_by", "by");
pub static RENAME_VALUES: Shape = shape(
    "rename_values",
    codes::VALUE_NAME_CASE,
    "rename `{}` to `{}` everywhere",
    "",
);
pub static SAME_PLACE: Shape = shape(
    "same_place",
    codes::SAME_PLACE_READ_WRITE,
    "compute the right side {}: otherwise the order the two sides run in decides the result",
    "",
);
pub static TUPLE_ASSIGN: Shape = shape(
    "tuple_assign",
    codes::UNEXPECTED_TOKEN,
    "CP Lang reads numbers by token: `let n, m: Int = read()`",
    "",
);
pub static TUPLE_ASSIGN_2: Shape = shape(
    "tuple_assign_2",
    codes::EXPECTED_TOKEN,
    "several names are assigned at once in parentheses: `(a, b) = (b, a)`",
    "",
);
pub static RUST_REPEAT_2: Shape = shape(
    "rust_repeat_2",
    codes::REMOVED_SYNTAX,
    "write `[{}].filled({})`",
    "",
);
pub static C_CAST: Shape = shape("c_cast", codes::REMOVED_SYNTAX, "write `{}(...)`", "");
pub static THREE_WAY: Shape = shape(
    "three_way",
    codes::REMOVED_SYNTAX,
    "`cmp(a, b)` gives `Ordering.Less`, `Equal` or `Greater`; `cmp((a, c), (b, d))` breaks a tie on `c`",
    "",
);
pub static THREE_WAY_2: Shape = shape(
    "three_way_2",
    codes::REMOVED_SYNTAX,
    "write `cmp({}, {})`",
    "",
);
pub static STRUCT_LITERAL_2: Shape = shape(
    "struct_literal_2",
    codes::EXPECTED_TOKEN,
    "use parentheses",
    "",
);
pub static PYTHON_FORMAT: Shape = shape(
    "python_format",
    codes::EXPECTED_TOKEN,
    "write each value in its hole: `\"{{x}} {{y:.2}}\"`",
    "the holes and the values don't pair up, so which value goes where is the writer's call",
);
pub static BARE_TUPLE_PATTERN_2: Shape = shape(
    "bare_tuple_pattern_2",
    codes::EXPECTED_TOKEN,
    "add the parentheses",
    "",
);
pub static PAREN_FOR_2: Shape = shape(
    "paren_for_2",
    codes::REMOVED_SYNTAX,
    "remove the parentheses",
    "",
);
pub static EMPTY_DICT: Shape = shape(
    "empty_dict",
    codes::TYPE_MISMATCH,
    "an empty {} is `{}`; its key and value types come from how it is used",
    "",
);
pub static ITERATOR_INDEX: Shape = shape(
    "iterator_index",
    codes::UNKNOWN_FIELD,
    "write the index",
    "",
);
/// Python's `heapq` and the `Heap` method each of its calls is: `{}` the heap, then the
/// other arguments.
pub static HEAP_METHOD_CALLS: (&[&str], &[(&str, &str)]) = (
    &["heapq"],
    &[("heappush", "{}.push({})"), ("heappop", "{}.pop()!")],
);

/// The `Heap` method call `form` of [`HEAP_METHOD_CALLS`], on heap `h` with arguments `rest`.
pub fn heap_method(form: &str, h: &str, rest: &str) -> String {
    form.replacen("{}", h, 1).replacen("{}", rest, 1)
}
pub static HEAP_METHODS: Shape = shape(
    "heap_methods",
    codes::UNRESOLVED_NAME,
    "a heap is std's `Heap`, with methods: `{}`",
    "",
);
pub static C_CAST_FLOAT: Shape = shape(
    "c_cast_float",
    codes::REMOVED_SYNTAX,
    "a float is made with `F64(x)`",
    "",
);
pub static C_CAST_INT: Shape = shape(
    "c_cast_int",
    codes::REMOVED_SYNTAX,
    "an integer is made with `Int(x)`, and an `Int` is already 64 bits",
    "",
);

pub static FLOOR_DIVISION: Shape = shape(
    "floor_division",
    codes::UNEXPECTED_TOKEN,
    "`/` on two `Int`s already rounds down: `7 / 2` is 3, `-7 / 2` is -4",
    "",
);
pub static C_MAIN: Shape = shape(
    "c_main",
    codes::REMOVED_SYNTAX,
    "remove `int main() {{` and its `}}`, and move the body out one level",
    "",
);
pub static C_MAIN_2: Shape = shape("c_main_2", codes::REMOVED_SYNTAX, "unwrap `main`", "");
pub static INCREMENT: Shape = shape(
    "increment",
    codes::UNKNOWN_CHAR,
    "replace `{}` with ` {} 1`",
    "",
);
pub static REPLACE_WITH: Shape = shape(
    "replace_with",
    codes::UNEXPECTED_TOKEN,
    "replace with `{}`",
    "",
);
pub static POSTFIX_OPTIONAL: Shape = shape(
    "postfix_optional",
    codes::EXPECTED_TYPE,
    "write `?T`, as in `?Int`, for a `T` or `None`",
    "",
);
pub static POSTFIX_OPTIONAL_2: Shape = shape(
    "postfix_optional_2",
    codes::EXPECTED_TYPE,
    "move the `?` to the front",
    "",
);
pub static BRACKET_TYPE_ARGS: Shape = shape(
    "bracket_type_args",
    codes::EXPECTED_TYPE,
    "`[...]` is a list or an index; a type's arguments go in `<>`",
    "",
);

pub static KEYED_COUNT: Shape = shape(
    "keyed_count",
    codes::TYPE_MISMATCH,
    "test a key with `in`: `{}`",
    "",
);
pub static MAP_INSERT: Shape = shape(
    "map_insert",
    codes::UNKNOWN_FIELD,
    "`{}[{}] = {}` replaces a key already there, which C++'s `{}` keeps: `{}`",
    "",
);
pub static FLOAT_TEXT: Shape = shape(
    "float_text",
    codes::UNKNOWN_FIELD,
    "a float's text is an interpolation: `{}`",
    "",
);
pub static SLICE_CALL: Shape = shape(
    "slice_call",
    codes::WRONG_ARG_COUNT,
    "a slice indexes a range of positions: `{}`",
    "",
);
pub static JOIN_RECEIVER: Shape = shape(
    "join_receiver",
    codes::UNKNOWN_FIELD,
    "`{}` is called on a `{}`: `{}`",
    "",
);
pub static LIST_RESIZE: Shape = shape(
    "list_resize",
    codes::WRONG_ARG_COUNT,
    "`{}` takes `{}` too: `{}`",
    "what the left-out argument is is the writer's call",
);
pub static MAP_GET_DEFAULT: Shape = shape(
    "map_get_default",
    codes::WRONG_ARG_COUNT,
    "a default for a missing key is given with `??`: `{}`",
    "",
);
/// Other languages' argument labels and CP Lang's for the same argument: Python's
/// `sorted(key=f)` is `sorted(by: f)` (`arg_name`).
pub static ARG_NAMES: [(&str, &str); 1] = [("key", "by")];
pub static ARG_NAME: Shape = shape(
    "arg_name",
    codes::UNKNOWN_ARG_NAME,
    "CP Lang names this argument `{}`",
    "",
);

/// Every shape row; `all` walks them after the named rows.
pub static SHAPES: &[&Shape] = &[
    &ARROW_LAMBDA,
    &WRITE,
    &BAD_OPERANDS_2,
    &BAD_OPERANDS_3,
    &CHANGES,
    &CHAR_LITERAL_FIX,
    &CMP_TOKEN,
    &CMP_TOKEN_2,
    &CMP_TOKEN_3,
    &COLON_RETURN_TYPE,
    &CPP_NPOS,
    &C_ADDRESS,
    &C_AUTO,
    &C_CASE,
    &C_CASE_2,
    &C_COUNTDOWN_REPORT,
    &C_COUNTDOWN_REPORT_2,
    &C_DECL_ERROR,
    &C_DEREF,
    &C_FOR,
    &C_FOR_2,
    &C_RANGE_FOR,
    &C_RANGE_FOR_2,
    &C_RANGE_FOR_3,
    &C_TERNARY,
    &C_TERNARY_2,
    &EMPTY_BRACES,
    &EMPTY_TYPE_ARGS,
    &EMPTY_TYPE_ARGS_2,
    &ENUM_TAGS,
    &FOREIGN_NEW,
    &FOREIGN_NEW_2,
    &FOREIGN_STEP,
    &FOREIGN_THEN,
    &FOR_OF,
    &F_STRING_PREFIX,
    &F_STRING_PREFIX_2,
    &INDEX_ITEM,
    &INDEX_ITEM_2,
    &KEYED_FIND,
    &KEYWORD_ARG,
    &LIST_IN,
    &LIST_IN_2,
    &LIST_PATTERN,
    &MEMBER_ADVICE_3,
    &MEMBER_ADVICE_4,
    &MEMBER_FOR_CALL_2,
    &NO_OPERATOR_IMPL_2,
    &NO_OPERATOR_IMPL_3,
    &OLD_OPTIONAL_SPELLING,
    &PAREN_FOR,
    &PYTHON_SPLAT,
    &PYTHON_SPLAT_2,
    &PYTHON_TERNARY,
    &REVERSED_SLICE,
    &REVERSE_VIEW_HELP,
    &RUST_CLOSURE,
    &RUST_PRINT,
    &RUST_REPEAT,
    &STATEMENT_END_HELP,
    &STATEMENT_END_HELP_2,
    &SUM,
    &SUM_2,
    &C_ADDRESS_2,
    &UNDECLARED_RETURN,
    &UNKNOWN_MEMBER_10,
    &UNKNOWN_MEMBER_4,
    &UNKNOWN_MEMBER_5,
    &UNKNOWN_MEMBER_9,
    &TUPLE_PARTS,
    &WITHOUT,
    &LITERAL,
    &INDEX_OF,
    &PARTITION_POINT,
    &STR_TEST,
    &BY_TWIN,
    &RENAME_VALUES,
    &SAME_PLACE,
    &TUPLE_ASSIGN,
    &TUPLE_ASSIGN_2,
    &RUST_REPEAT_2,
    &C_CAST,
    &STRUCT_LITERAL_2,
    &THREE_WAY,
    &THREE_WAY_2,
    &PYTHON_FORMAT,
    &BARE_TUPLE_PATTERN_2,
    &PAREN_FOR_2,
    &EMPTY_DICT,
    &ITERATOR_INDEX,
    &HEAP_METHODS,
    &C_CAST_FLOAT,
    &C_CAST_INT,
    &FLOOR_DIVISION,
    &C_MAIN,
    &C_MAIN_2,
    &INCREMENT,
    &REPLACE_WITH,
    &POSTFIX_OPTIONAL,
    &POSTFIX_OPTIONAL_2,
    &BRACKET_TYPE_ARGS,
    &KEYED_COUNT,
    &MAP_INSERT,
    &FLOAT_TEXT,
    &SLICE_CALL,
    &JOIN_RECEIVER,
    &LIST_RESIZE,
    &MAP_GET_DEFAULT,
    &ARG_NAME,
];

/// The old adjacency builder accepted a type as its output selector.
pub fn output_builder(
    module: &str,
    callee: &str,
    label: &str,
    output: &str,
    input: &str,
) -> Option<String> {
    match (module, callee, label, output) {
        ("std.graph", "adjacency", "into", "Bitset") => Some(format!("Bitset.undirected({input})")),
        _ => None,
    }
}

/// Decision 550 separates folds with a seed and reductions without an identity.
pub fn sequence_fold(module: &str, method: &str) -> bool {
    (module, method) == ("std.seq", "fold")
}

/// These function items have their own FromOp implementations. Missing bounds
/// on the element (e.g. Bounded for max) must keep the trait diagnostic.
pub fn fold_operator(module: &str, name: &str) -> bool {
    matches!(
        (module, name),
        ("std.ops", "min" | "max") | ("std.math", "gcd")
    )
}

pub fn fold_call(receiver: &str, op: &str, seed: Option<&str>) -> String {
    match seed {
        Some(init) => format!("{receiver}.fold_from({init}, {op})"),
        None => format!("{receiver}.reduce({op})"),
    }
}

/// Decision 511 keeps just the reversed scan spelling.
pub fn suffix_scan(callee: &str, op: &str, receiver: &str) -> Option<String> {
    (callee == "suffix_fold").then(|| format!("{receiver}.rev.scan({op})"))
}

pub fn shuffle_help(member: &str, receiver: &str, range_item: bool) -> Option<String> {
    if member != "shuffled" {
        return None;
    }
    if range_item {
        if let Some(r) = receiver.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            if !r.contains(',') {
                return Some(format!("this list holds one range. To shuffle its numbers, write `var xs = List({r})`, then `rng.shuffle(mut xs)`"));
            }
        }
    }
    Some(format!(
        "shuffle a mutable list in place with an Rng from std.rand: `rng.shuffle(mut {receiver})`"
    ))
}

pub const ORDERED: &[&str] = &[
    "pop_first",
    "pop_last",
    "first_ge",
    "first_gt",
    "last_le",
    "last_lt",
];

pub fn ordered_help(module: &str, ty: &str, member: &str) -> Option<String> {
    if module != "std.hash" || !ORDERED.contains(&member) {
        return None;
    }
    let ordered = match ty {
        "HashSet" => "Set",
        "HashMap" => "Map",
        _ => return None,
    };
    Some(format!("a {ty} has no order; use {ordered} for `{member}`"))
}

/// Decision 511 hoists both scans, so computing all the omissions takes linear time.
pub const EXCLUDED_FOLD: &str = "prefix_excl";

pub fn excluded_scans(receiver: &str, op: &str, domain: Option<&str>) -> Option<(String, String)> {
    let (walk, left, right) = match domain {
        Some(d) => (format!("[{d}] i => "), "pre[i.l]", "suf[i.r]"),
        None => (
            format!("{receiver}.keys.map(i => "),
            "pre.cut(i)",
            "suf.cut(i + 1)",
        ),
    };
    let combine = match op {
        "+" | "*" | "^" | "|" | "&" | "and" | "or" => format!("{left} {op} {right}"),
        "min" | "max" | "gcd" => format!("{op}({left}, {right})"),
        _ => return None,
    };
    let scans = format!("let pre = {receiver}.scan({op})\nlet suf = {receiver}.rev.scan({op})\n");
    let end = if domain.is_some() { "" } else { ")" };
    Some((scans, format!("{walk}{combine}{end}")))
}

/// An unknown action label has its own diagnostic only when no constructor
/// accepts it. A different label or positional count can also rule out a form.
pub fn unsupported_action<'a>(
    given: &[&str],
    mut accepted: impl Iterator<Item = &'a str>,
) -> Option<&'static str> {
    (given.contains(&"act") && !accepted.any(|label| label == "act"))
        .then_some("drop `act:`, or use `SegTree(op, a, act: ...)` for range updates")
}

pub fn operation_bound(module: &str, name: &str) -> bool {
    matches!(
        (module, name),
        ("std.algebra", "FromOp" | "Folds") | ("std.segtree", "TreeFold")
    )
}

pub const OPERATOR_TUPLE_HELP: &str =
    "use `each(+, max)` to apply operators per component, or `Semiring(max, +)` for a semiring";
