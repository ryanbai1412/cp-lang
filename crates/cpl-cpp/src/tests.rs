use super::*;
use crate::assemble::NOTE;
use cpl_ir::ops::Fault;
use cpl_ty::intr::*;
use std::fmt::Display;

/// Every `GLUE` name is one the runtime defines.
#[test]
fn the_glue_is_the_runtimes() {
    let glue = glue_text().concat();
    for g in GLUE {
        assert!(glue.contains(g), "{g}");
    }
}

/// No GLUE line computes a value: the `cpl_` names it uses are GLUE's own,
/// never a value helper's, an op row's or a CP value type's, so its
/// arithmetic and container calls are on its own state; and each name it defines is on the
/// frozen `GLUE` list (decision 715's GLUE ruling).
#[test]
fn no_glue_line_computes_a_value() {
    let names = |text: &str| -> Vec<String> {
        let b = text.as_bytes();
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            if text[i..].starts_with("cpl_") && (i == 0 || !word(b[i - 1])) {
                let n = b[i..].iter().take_while(|&&c| word(c)).count();
                out.push(text[i..i + n].to_string());
                i += n;
            } else {
                i += 1;
            }
        }
        out
    };
    let rows: String = ops::cpp_runtime_pieces()
        .into_iter()
        .map(|(_, t)| t)
        .collect();
    // No value type, value helper or op row is on the list.
    let value = no_parts("cpl_unit") + &with_parts(BOOL_CELL, &[]) + &rows + &ops::cpp_rand();
    // A runtime line defines the first `cpl_` name of a `static`, `struct` or noreturn head.
    let defined: Vec<String> = value
        .lines()
        .map(|l| l.trim_start())
        .map(|l| {
            if l.starts_with("template <") {
                l.split_once("> ").map_or(l, |x| x.1)
            } else {
                l
            }
        })
        .filter(|l| {
            ["static", "struct", "CPL_NORETURN"]
                .iter()
                .any(|h| l.starts_with(h))
        })
        .filter_map(|l| names(l).into_iter().next())
        .collect();
    for g in GLUE {
        assert!(
            !defined.iter().any(|d| d == g),
            "{g} is on the GLUE list but the value runtime defines it"
        );
    }
    // The input state (`ops::CPP_INPUT`), which GLUE's fill and argument line set up.
    let state = names(ops::CPP_INPUT);
    for text in glue_text() {
        for (k, line) in text.lines().enumerate() {
            for n in names(line) {
                assert!(
                    GLUE.contains(&n.as_str()) || state.contains(&n),
                    "GLUE line {k} names {n}, not GLUE's: {line}"
                );
            }
        }
    }
    // Nor does GLUE name an op: no `cpl_` name any op of `ops.rs` is spelt with, but the
    // input state an input op reads.
    let kinds = [
        ops::Operand::Int,
        ops::Operand::U64,
        ops::Operand::I128,
        ops::Operand::F64,
        ops::Operand::Bool,
        ops::Operand::Char,
        ops::Operand::Other,
    ];
    let glue = names(&glue_text().concat());
    for &(name, i) in ops::INTRINSICS {
        let Some(op) = i.op() else { continue };
        for k in kinds {
            for n in names(&ops::cpp_text(op, k, false)) {
                assert!(
                    GLUE.contains(&n.as_str()) || state.contains(&n) || !glue.contains(&n),
                    "GLUE names {n}, which op {name} is spelt with"
                );
            }
        }
    }
}

/// An `F64` as C's `%a` prints it, so a result compares bit for bit.
fn hex(x: f64) -> String {
    if x.is_nan() {
        return if x.is_sign_negative() { "-nan" } else { "nan" }.to_string();
    }
    if x.is_infinite() {
        return if x < 0.0 { "-inf" } else { "inf" }.to_string();
    }
    let sign = if x.is_sign_negative() { "-" } else { "" };
    let bits = x.to_bits();
    let (e, m) = ((bits >> 52) & 0x7ff, bits & ((1 << 52) - 1));
    if e == 0 && m == 0 {
        return format!("{sign}0x0p+0");
    }
    let (lead, e) = if e == 0 {
        (0, -1022)
    } else {
        (1, e as i64 - 1023)
    };
    let mut digits = format!("{m:013x}");
    while digits.ends_with('0') {
        digits.pop();
    }
    let dot = if digits.is_empty() { "" } else { "." };
    format!("{sign}0x{lead}{dot}{digits}p{e:+}")
}

fn expect<T: Display>(r: Result<T, Fault>) -> String {
    match r {
        Ok(v) => format!("{v}\n"),
        Err(f) => format!("trap: {}: line 0: {}\n", f.code(), f.message()),
    }
}

/// An op as the emitter spells it on `Int` storage.
fn spell(op: Intr, args: &[&str]) -> String {
    substitute(ops::cpp_text(op, ops::Operand::Other, false), args)
}

fn substitute(template: String, args: &[&str]) -> String {
    let mut s = template
        .replace("$>", "")
        .replace("$R", "$0")
        .replace("$W", "INT64_C(8)")
        .replace("$T", "cpl_raw<int64_t>")
        .replace("$C", "cpl_clone(")
        .replace("$D", ")");
    for (k, x) in args.iter().enumerate() {
        s = s.replace(&format!("$<{k}"), x).replace(&format!("${k}"), x);
    }
    s
}

#[allow(clippy::disallowed_methods)]
#[test]
fn runtime_agrees_with_ops() {
    let memory = Limits::default().memory as i64;
    let ints = [
        -i64::MAX,
        -64,
        -3,
        -2,
        -1,
        0,
        1,
        2,
        3,
        62,
        63,
        64,
        1 << 32,
        i64::MAX,
    ];
    let words = [0, 1, 2, 3, 63, 64, 65, 1 << 32, 1 << 63, u64::MAX];
    let ops = [
        Intr::Add,
        Intr::Sub,
        Intr::Mul,
        Intr::Div,
        Intr::Rem,
        Intr::DivOrZero,
        Intr::RemOrZero,
        Intr::Pow,
        Intr::Shl,
        Intr::Shr,
        Intr::BitAnd,
        Intr::BitOr,
        Intr::BitXor,
    ];
    let (mut cases, mut want) = (Vec::new(), String::new());
    let mut case = |c: String, w: String| {
        cases.push(c);
        want.push_str(&w);
    };
    let call = |op: Intr, unsigned: bool, a: &str, b: &str| match ops::cpp(op, unsigned) {
        Some(ops::Cpp::Call(f)) => format!("{f}({a}, {b})"),
        Some(ops::Cpp::Infix(o)) => format!("({a} {o} {b})"),
        None => panic!("{op:?} has no C++"),
    };
    for a in ints {
        case(
            format!("printf(\"%lld\\n\", (long long)cpl_neg(INT64_C({a})));"),
            expect(ops::neg(a)),
        );
        case(
            format!(
                "printf(\"%zu\\n\", (size_t){}.n);",
                spell(Intr::RawNew, &[&format!("INT64_C({a})"), "INT64_C(0)"])
            ),
            expect(ops::storage_size(a, 8, memory)),
        );
        let one = substitute(
            ops::cpp_text(Intr::RawNew, ops::Operand::Other, true),
            &[&format!("INT64_C({a})"), "INT64_C(0)"],
        );
        case(
            format!("printf(\"%zu\\n\", (size_t){one}.n);"),
            expect(ops::storage_size(a, 8, memory).map(|_| 1)),
        );
        case(
            format!(
                "cpl_raw<int64_t> r(3, 7); printf(\"%d\\n\", (int){});",
                spell(Intr::RawGet, &["r", &format!("INT64_C({a})")])
            ),
            expect(ops::cell(a, 3, false).map(|_| 7)),
        );
        case(
            format!(
                "cpl_raw<int64_t> r(3); {}; printf(\"7\\n\");",
                spell(Intr::RawSet, &["r", &format!("INT64_C({a})"), "INT64_C(7)"])
            ),
            expect(ops::cell(a, 3, true).map(|_| 7)),
        );
    }
    let wrapping = [
        Intr::AddWrap,
        Intr::SubWrap,
        Intr::MulWrap,
        Intr::PowWrap,
        Intr::ShlWrap,
    ];
    for op in wrapping {
        for a in ints {
            for b in ints {
                let c = call(
                    op,
                    false,
                    &format!("INT64_C({a})"),
                    &format!("INT64_C({b})"),
                );
                case(
                    format!("printf(\"%lld\\n\", (long long){c});"),
                    expect(ops::int(op, a, b)),
                );
            }
        }
    }
    for op in ops {
        for a in ints {
            for b in ints {
                let c = call(
                    op,
                    false,
                    &format!("INT64_C({a})"),
                    &format!("INT64_C({b})"),
                );
                let expected = match ops::int(op, a, b) {
                    Ok(n) => format!("{n}\n"),
                    Err(f) => {
                        let trap = cpl_ir::run::Trap::at_int(f, op, a, b);
                        format!("trap: {}: line 0: {}\n", f.code(), trap.msg)
                    }
                };
                case(format!("printf(\"%lld\\n\", (long long){c});"), expected);
            }
        }
        let shift = matches!(op, Intr::Shl | Intr::Shr);
        for a in words {
            // A shift's amount is an `Int`, given to `ops::word` as its bits.
            let amounts: Vec<u64> = if shift {
                ints.iter().map(|b| *b as u64).collect()
            } else {
                words.to_vec()
            };
            for b in amounts {
                let bs = if shift {
                    format!("INT64_C({})", b as i64)
                } else {
                    format!("UINT64_C({b})")
                };
                let c = call(op, true, &format!("UINT64_C({a})"), &bs);
                case(
                    format!("printf(\"%llu\\n\", (unsigned long long){c});"),
                    expect(ops::word(op, a, b)),
                );
            }
        }
    }
    for a in words {
        case(
            format!("printf(\"%lld\\n\", (long long)cpl_int_of_u64(UINT64_C({a})));"),
            expect(ops::int_of_u64(a)),
        );
        for (op, f) in [
            (Intr::Popcount, "cpl_popcount"),
            (Intr::Ctz, "cpl_ctz"),
            (Intr::Clz, "cpl_clz"),
            (Intr::BitWidth, "cpl_bit_width"),
            (Intr::BitCeil, "cpl_bit_ceil"),
        ] {
            case(
                format!("printf(\"%lld\\n\", (long long){f}(UINT64_C({a})));"),
                expect(ops::bit_count(op, a)),
            );
        }
    }
    for (op, f) in [
        (Intr::CheckKey, "cpl_check_key"),
        (Intr::CheckRange, "cpl_check_range"),
        (Intr::CheckVariant, "cpl_check_variant"),
        (Intr::CheckToken, "cpl_check_token"),
        (Intr::CheckInput, "cpl_check_input"),
    ] {
        for ok in [true, false] {
            case(
                format!("{f}({ok}); printf(\"0\\n\");"),
                expect(ops::check(op, ok).map(|_| 0)),
            );
        }
    }
    let floats = [
        -1e300,
        -9223372036854775808.0,
        -2.5,
        -1.0,
        -0.5,
        0.0,
        0.5,
        1.5,
        2.0,
        9223372036854774784.0,
        9223372036854775808.0,
        f64::NAN,
        f64::INFINITY,
    ];
    for x in floats {
        let c = format!("{:?}", f64::from_bits(x.to_bits()));
        let lit = if x.is_nan() {
            "__builtin_nan(\"\")".to_string()
        } else if x.is_infinite() {
            "__builtin_inf()".to_string()
        } else {
            c
        };
        for r in [
            Rounding::Floor,
            Rounding::Ceil,
            Rounding::Round,
            Rounding::Trunc,
        ] {
            case(
                format!(
                    "printf(\"%lld\\n\", (long long)cpl_int_of_f64({}({lit})));",
                    r.cpp()
                ),
                expect(ops::to_int(r, x)),
            );
        }
        for f in [
            FloatFn::Sqrt,
            FloatFn::Sin,
            FloatFn::Cos,
            FloatFn::Tan,
            FloatFn::Asin,
            FloatFn::Acos,
            FloatFn::Atan2,
            FloatFn::Hypot,
            FloatFn::Exp,
            FloatFn::Ln,
        ] {
            case(
                format!("printf(\"%a\\n\", {}({lit}, 0.75));", f.cpp()).replace(
                    ", 0.75)",
                    if matches!(f, FloatFn::Atan2 | FloatFn::Hypot) {
                        ", 0.75)"
                    } else {
                        ")"
                    },
                ),
                format!("{}\n", hex(ops::float_fn(f, x, 0.75).unwrap())),
            );
        }
    }
    let long = "9".repeat(40);
    for t in [
        "0",
        "-0",
        "+5",
        "007",
        "-",
        "+",
        "1-",
        "--1",
        "+-1",
        "12a",
        "9223372036854775807",
        "9223372036854775808",
        "-9223372036854775807",
        "-9223372036854775808",
        "+9223372036854775808",
        "18446744073709551615",
        "18446744073709551616",
        "170141183460469231731687303715884105727",
        "170141183460469231731687303715884105728",
        "-170141183460469231731687303715884105728",
        "-170141183460469231731687303715884105729",
        &long,
    ] {
        // Each token row's value, as its two words, or the trap naming the token and the type.
        for (row, v) in [
            ("int", ops::int_token(t).map(|v| v as u128)),
            ("u64", ops::u64_token(t).map(u128::from)),
            ("i128", ops::i128_token(t).map(|v| v as u128)),
        ] {
            let want = match v {
                Ok(v) => format!("{} {}\n", (v >> 64) as u64, v as u64),
                Err(f) => {
                    let msg = cpl_ir::run::Trap::at_token(f, Some(t)).msg;
                    format!("trap: {}: line 0: {msg}\n", f.code())
                }
            };
            case(
                format!(
                    "{{ unsigned __int128 v = (unsigned __int128)cpl_{row}_token(std::string({t:?})); \
                     printf(\"%llu %llu\\n\", (unsigned long long)(v >> 64), (unsigned long long)v); }}"
                ),
                want,
            );
        }
    }
    for t in [
        "",
        " ",
        "12 34",
        " 7 \t\r\nx",
        "ab\n",
        "\t\r \n\n",
        "x  \r",
        "-5\r\n",
    ] {
        let (b, n) = (t.as_bytes(), t.len());
        let v = format!("std::string_view({t:?}, {n})");
        for i in 0..=n {
            for (f, r) in [
                ("skip_space", ops::skip_space(b, i)),
                ("skip_word", ops::skip_word(b, i)),
                ("skip_blank", ops::skip_blank(b, i)),
            ] {
                case(format!("printf(\"%zu\\n\", cpl_{f}({v}, {i}));"), expect(r));
            }
            for k in i..=n {
                case(
                    format!("printf(\"%zu\\n\", cpl_after_token({v}, {i}, {k}));"),
                    expect(ops::after_token(b, i, k)),
                );
            }
        }
    }
    for n in [i64::MIN + 1, -1, 0, 1, 2, 3, 4, i64::MAX] {
        case(
            format!("printf(\"%zu\\n\", cpl_out_len({n}LL, 3));"),
            expect(ops::out_len(n, 3)),
        );
    }
    for c in 0..=u8::MAX {
        case(
            format!("printf(\"%d\\n\", (int)cpl_space({c}));"),
            format!("{}\n", i32::from(ops::is_space(c))),
        );
    }
    let halves = |w: i128| format!("{} {}", (w as u128 >> 64) as u64, w as u64);
    let wide = |w: i128| {
        let (hi, lo) = ((w as u128 >> 64) as u64, w as u64);
        format!("(__int128)(((unsigned __int128)UINT64_C({hi}) << 64) | UINT64_C({lo}))")
    };
    let wides = [
        i128::MIN,
        -(1 << 100),
        -3,
        -2,
        -1,
        0,
        1,
        2,
        3,
        64,
        127,
        128,
        1 << 64,
        i128::MAX,
    ];
    let wide_ops = [
        Intr::Add,
        Intr::Sub,
        Intr::Mul,
        Intr::Div,
        Intr::Rem,
        Intr::DivOrZero,
        Intr::RemOrZero,
        Intr::Pow,
        Intr::BitAnd,
        Intr::BitOr,
        Intr::BitXor,
    ];
    for op in wide_ops {
        let Some(ops::Cpp::Call(f)) = ops::cpp_wide(op) else {
            panic!("{op:?} has no I128 C++ helper");
        };
        for a in wides {
            for b in wides {
                case(
                    format!("__int128 r = {f}({}, {}); printf(\"%llu %llu\\n\", (unsigned long long)((unsigned __int128)r >> 64), (unsigned long long)r);", wide(a), wide(b)),
                    expect(ops::wide(op, a, b).map(halves)),
                );
            }
        }
    }
    let floats = [
        0.0,
        -0.0,
        1.5,
        -2.25,
        1e300,
        -1e-300,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        -f64::NAN,
    ];
    for x in floats {
        let b = x.to_bits();
        case(
            format!("double x; uint64_t b = UINT64_C({b}); memcpy(&x, &b, 8); printf(\"%llu\\n\", (unsigned long long)cpl_f64_bits(x));"),
            format!("{b}\n"),
        );
    }
    let mut cpp = runtime(&Limits::default());
    // Traps exit the process. Keep each operation in its own child, but
    // compile the fork/wait loop just once for the whole table.
    cpp.push_str("#include <sys/wait.h>\nstatic void run_case(int i) {\n    switch (i) {\n");
    for (i, c) in cases.iter().enumerate() {
        cpp += &format!("    case {i}: {{ {c} }} break;\n");
    }
    cpp.push_str("    }\n}\n");
    cpp += &format!(
        "int main() {{\n    for (int i = 0; i < {}; ++i) {{\n",
        cases.len()
    );
    cpp.push_str(
        r#"        pid_t child = fork();
        if (child < 0) return 1;
        if (child == 0) {
            if (dup2(1, 2) < 0) _exit(1);
            run_case(i);
            fflush(stdout);
            _exit(0);
        }
        int status;
        if (waitpid(child, &status, 0) < 0 || !WIFEXITED(status)) return 1;
        if (WEXITSTATUS(status) != 0 && WEXITSTATUS(status) != 3) return 1;
    }
}
"#,
    );
    // A correct final value can hide undefined intermediate arithmetic,
    // e.g. negating I128.MIN to correct a negative remainder.
    let flags = [
        "-std=c++17",
        "-O1",
        "-fsanitize=signed-integer-overflow",
        "-fno-sanitize-recover=signed-integer-overflow",
        "-w",
        "-x",
        "c++",
    ];
    let (bin, _) = cxx::build(cpp.as_bytes(), &flags).unwrap();
    let out = std::process::Command::new(bin).output().unwrap();
    assert!(
        out.status.success(),
        "runtime comparison: {}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .last()
            .unwrap_or_default()
    );
    let got = String::from_utf8_lossy(&out.stdout);
    for ((c, g), w) in cases
        .iter()
        .zip(got.split_inclusive('\n'))
        .zip(want.split_inclusive('\n'))
    {
        assert_eq!(g, w, "{c}");
    }
    assert_eq!(got.lines().count(), cases.len());
}

/// Only cells that can own storage need an empty initial value and a release.
/// Count value-initializations without ever reading an unset plain cell.
#[test]
#[allow(clippy::disallowed_methods)]
fn storage_initializes_and_releases_only_owning_cells() {
    let mut cpp = String::from("static int cleared = 0;\n");
    cpp.push_str(&runtime(&Limits::default()).replace("new T[k]()", "new T[(cleared += k, k)]()"));
    cpp.push_str(concat!(
        "static int drops = 0;\n",
        "struct Held { int64_t x; };\n",
        "template <> constexpr bool cpl_plain<Held> = false;\n",
        "static void cpl_drop(Held&) { drops += 1; }\n",
        "struct Flat { int64_t x; };\n",
        "static void cpl_drop(Flat&) { drops += 100; }\n",
        "int main() {\n",
        "    cpl_raw<Held> h(3); cpl_drop(h);\n",
        "    cpl_raw<Flat> f(7); cpl_drop(f);\n",
        "    printf(\"%d %d %d\\n\", cleared, drops, (int)(h.p == nullptr && f.p == nullptr));\n",
        "}\n",
    ));
    let flags = ["-std=c++17", "-O1", "-w", "-x", "c++"];
    let (bin, _) = cxx::build(cpp.as_bytes(), &flags).unwrap();
    let out = std::process::Command::new(bin).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "3 3 1\n");
}

/// A write releases the old element exactly once. A take empties the
/// original cell and transfers its value to the caller.
#[test]
#[allow(clippy::disallowed_methods)]
fn replacing_and_taking_a_cell_preserves_ownership() {
    let mut cpp = runtime(&Limits::default());
    cpp.push_str(
        r#"
struct Held { int id; };
template <> constexpr bool cpl_plain<Held> = false;
static void cpl_drop(Held& x) { if (x.id) printf("%d", x.id); }
int main() {
    cpl_raw<Held> r(1);
    r[0] = Held{3};
    cpl_set(r, 0, Held{7});
    Held item = cpl_take_cell(r, 0);
    if (r[0].id != 0) return 1;
    cpl_drop(r);
    cpl_drop(item);
    cpl_raw<int64_t> plain(1, 5);
    auto x = cpl_take_cell(plain, 0);
    if (x != 5 || plain[0] != 5) return 1;
    auto lend = [&]() -> int64_t& { x = 9; return plain[0]; };
    cpl_store(lend(), x);
    if (plain[0] != 9) return 1;
    cpl_drop(plain);
}
"#,
    );
    let flags = ["-std=c++17", "-O2", "-x", "c++"];
    let (bin, _) = cxx::build(cpp.as_bytes(), &flags).unwrap();
    let out = std::process::Command::new(bin).output().unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"37");
}

/// A record can reach its own type through a buffer. Both operations
/// must find the record visitor and the buffer overload at instantiation.
#[test]
#[allow(clippy::disallowed_methods)]
fn recursive_owners_clone_and_release_each_level() {
    let mut cpp = runtime(&Limits::default());
    cpp.push_str(
        r#"
struct Node { int key; cpl_raw<Node> children; };
template <> constexpr bool cpl_plain<Node> = false;
template <class F> static void cpl_fields(Node& n, F visit) { visit(n.children); }
int main() {
    Node root{1, cpl_raw<Node>(1)};
    root.children[0] = Node{2, cpl_raw<Node>(1)};
    root.children[0].children[0].key = 3;
    Node copy = cpl_clone(root);
    if (root.children.p == copy.children.p ||
        root.children[0].children.p == copy.children[0].children.p) return 1;
    cpl_drop(root);
    if (root.children.p || copy.children[0].children[0].key != 3) return 2;
    cpl_drop(copy);
    return copy.children.p != nullptr;
}
"#,
    );
    let flags = ["-std=c++17", "-O2", "-x", "c++"];
    let (bin, _) = cxx::build(cpp.as_bytes(), &flags).unwrap();
    assert!(std::process::Command::new(bin).status().unwrap().success());
}

/// The scope guard borrows each slot, including slots reassigned after
/// entry. The release order is the IR's, even on an early return.
#[test]
#[allow(clippy::disallowed_methods)]
fn a_scope_releases_current_values_in_order_and_a_move_empties_its_slot() {
    let mut cpp = runtime(&Limits::default());
    cpp.push_str(
        r#"
struct Slot { int id; };
static void cpl_drop(Slot& s) { printf("%d", s.id); }
static Slot take(bool early) {
    Slot a{1}, b{2}, c{3};
    auto guard = cpl_release(c, a, b);
    b = Slot{4};
    if (early) return cpl_take(a);
    return cpl_take(c);
}
int main() {
    Slot result = take(true);
    cpl_drop(result);
}
"#,
    );
    let flags = ["-std=c++17", "-O2", "-x", "c++"];
    let (bin, _) = cxx::build(cpp.as_bytes(), &flags).unwrap();
    let out = std::process::Command::new(bin).output().unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"3041");
}

#[test]
fn a_judge_file_starts_with_its_source_and_the_comment_ends_where_it_should() {
    let version = "0.3.0-edge+0123456789ab";
    let title = format!("Compiled by CP Lang v{version} (https://cp-lang.org)");
    let f = headed("print(1) // a */ b\n", "int main() {}\n", version);
    assert_eq!(
        f,
        format!("/*\n{title}\n\n{NOTE}\nprint(1) // a * / b\n*/\nint main() {{}}\n")
    );
    assert_eq!(
        headed("x", "y", version),
        format!("/*\n{title}\n\n{NOTE}\nx\n*/\ny")
    );
    assert!(NOTE.lines().all(|l| l.len() <= 90), "{NOTE}");
}
