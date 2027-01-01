//! The oracle's model of each scalar op against the shared op table, on edge and seeded random
//! operands: two derivations from the spec that must agree. A disagreement is fixed against
//! the spec, with a corpus case, never by bending the model to the table.
use cpl_interp::model::{self, fault};
use cpl_interp::V;
use cpl_ir::ops::{self, Fault, Scalar};
use cpl_ty::intr::{FloatFn, Intr, Rounding};

fn scalar(v: &V) -> Scalar {
    match *v {
        V::Int(i) => Scalar::Int(i),
        V::U64(u) => Scalar::U64(u),
        V::I128(ref w) => Scalar::I128(**w),
        V::F64(x) => Scalar::F64(x.to_bits()),
        V::Bool(b) => Scalar::Bool(b),
        V::Char(c) => Scalar::Char(c),
        _ => unreachable!("not a scalar"),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum K {
    Int,
    U64,
    I128,
    F64,
    Bool,
    Char,
}

struct Gen(u64);
impl Gen {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^ (x >> 31)
    }
    /// An edge value of kind `k` half the time, else a random one of a random width.
    fn value(&mut self, k: K) -> V {
        let r = self.next();
        let edge = [
            0i128,
            1,
            -1,
            2,
            -2,
            3,
            7,
            63,
            64,
            65,
            127,
            128,
            129,
            i64::MAX as i128,
            -(i64::MAX as i128),
            i64::MIN as i128,
            u64::MAX as i128,
            i128::MAX,
            i128::MIN,
            1 << 62,
            (1 << 62) + 1,
            1 << 63,
            1 << 64,
            1 << 126,
        ];
        let w: i128 = match r % 2 {
            0 => edge[(r >> 8) as usize % edge.len()].wrapping_add(((r >> 40) % 3) as i128 - 1),
            _ => (i128::from(self.next()) << 64 | i128::from(self.next())) >> (self.next() % 127),
        };
        match k {
            K::Int => V::Int(w.clamp(-(i64::MAX as i128), i64::MAX as i128) as i64),
            K::U64 => V::U64(w as u64),
            K::I128 => V::I128(Box::new(w)),
            K::Bool => V::Bool(r & 4 != 0),
            K::Char => V::Char((w as u8) & 127),
            K::F64 => V::F64(match r % 3 {
                0 => [
                    0.0,
                    -0.0,
                    0.5,
                    -0.5,
                    1.5,
                    -2.5,
                    1e18,
                    9.223372036854775e18,
                    9.223372036854776e18,
                    -9.223372036854776e18,
                    f64::NAN,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                ][(r >> 8) as usize % 13],
                1 => w as f64 / (1u64 << (self.next() % 64)) as f64,
                _ => f64::from_bits(self.next()),
            }),
        }
    }
}

fn same(a: &Result<V, Fault>, b: &Result<V, Fault>) -> bool {
    match (a, b) {
        (Ok(V::F64(x)), Ok(V::F64(y))) => x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan()),
        (Ok(x), Ok(y)) => scalar(x) == scalar(y),
        (Err(x), Err(y)) => x == y,
        _ => false,
    }
}

#[test]
fn model_agrees_with_ops() {
    use Intr as I;
    let floats = [
        FloatFn::Sqrt,
        FloatFn::Sin,
        FloatFn::Cos,
        FloatFn::Tan,
        FloatFn::Asin,
        FloatFn::Acos,
        FloatFn::Exp,
        FloatFn::Ln,
    ];
    let ints = [
        I::Add,
        I::Sub,
        I::Mul,
        I::Div,
        I::Rem,
        I::DivOrZero,
        I::RemOrZero,
        I::Pow,
        I::Shl,
        I::Shr,
        I::BitAnd,
        I::BitOr,
        I::BitXor,
    ];
    let cmps = [I::Eq, I::Ne, I::Lt, I::Le, I::Gt, I::Ge];
    let mut cases: Vec<(Intr, Vec<K>)> = Vec::new();
    for op in ints
        .iter()
        .chain(&[I::AddWrap, I::SubWrap, I::MulWrap, I::PowWrap, I::ShlWrap])
    {
        cases.push((*op, vec![K::Int, K::Int]));
    }
    for op in ints {
        cases.extend([(op, vec![K::U64, K::U64]), (op, vec![K::I128, K::I128])]);
    }
    for op in [I::Pow, I::Shl, I::Shr] {
        cases.extend([(op, vec![K::U64, K::Int]), (op, vec![K::I128, K::Int])]);
    }
    for op in [
        I::Add,
        I::Sub,
        I::Mul,
        I::Div,
        I::Float(FloatFn::Atan2),
        I::Float(FloatFn::Hypot),
    ] {
        cases.push((op, vec![K::F64, K::F64]));
    }
    for op in cmps {
        for k in [K::Int, K::U64, K::I128, K::F64, K::Bool] {
            cases.push((op, vec![k, k]));
        }
    }
    cases.push((I::Below, vec![K::Int, K::Int]));
    for (op, k) in [
        (I::Neg, K::Int),
        (I::Abs, K::Int),
        (I::Neg, K::I128),
        (I::Abs, K::I128),
        (I::Neg, K::F64),
        (I::Abs, K::F64),
        (I::Not, K::Bool),
        (I::ToU64, K::Int),
        (I::FromU64, K::U64),
        (I::ToI128, K::Int),
        (I::I128OfU64, K::U64),
        (I::FromI128, K::I128),
        (I::U64OfI128, K::I128),
        (I::F64OfI128, K::I128),
        (I::ToF64, K::Int),
        (I::F64Bits, K::F64),
        (I::BitCeil, K::Int),
        (I::CharOf, K::Int),
        (I::CodeOf, K::Char),
    ] {
        cases.push((op, vec![k]));
    }
    for op in [I::Popcount, I::Ctz, I::Clz, I::BitWidth] {
        cases.extend([(op, vec![K::U64]), (op, vec![K::Int])]);
    }
    for f in floats {
        cases.push((I::Float(f), vec![K::F64]));
    }
    for r in [
        Rounding::Floor,
        Rounding::Ceil,
        Rounding::Round,
        Rounding::Trunc,
    ] {
        cases.push((I::ToInt(r), vec![K::F64]));
    }
    let (mut g, mut wrong) = (Gen(7), Vec::new());
    for (op, ks) in &cases {
        let mut shown = 0;
        for _ in 0..20_000 {
            let xs: Vec<V> = ks.iter().map(|&k| g.value(k)).collect();
            let sc: Vec<Scalar> = xs.iter().map(scalar).collect();
            let table = ops::scalar(*op, &sc).map(|r| {
                r.map(|s| match s {
                    Scalar::Int(i) => V::Int(i),
                    Scalar::U64(u) => V::U64(u),
                    Scalar::I128(w) => V::I128(Box::new(w)),
                    Scalar::F64(x) => V::F64(f64::from_bits(x)),
                    Scalar::Bool(b) => V::Bool(b),
                    Scalar::Char(c) => V::Char(c),
                })
            });
            let model = model::scalar(*op, &xs).map(|r| r.map_err(fault));
            let ok = match (&table, &model) {
                (Some(t), Some(m)) => same(t, m),
                (None, None) => true,
                _ => false,
            };
            if !ok && shown < 2 {
                shown += 1;
                wrong.push(format!("{op:?} {xs:?}: ops {table:?}, model {model:?}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} disagreements:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// The model computes from the spec alone: it names nothing of the shared op table, and the
/// run's `Fault` only in `fault`, the boundary that reports its traps.
#[test]
fn model_names_nothing_from_ops() {
    let src = include_str!("../src/model.rs");
    let (start, end) = (src.find("pub fn fault(").expect("model::fault"), src.len());
    let boundary = start + src[start..].find("\n}\n").map_or(end - start, |e| e + 3);
    for (i, l) in src
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.trim_start().starts_with("//"))
    {
        for word in [
            "ops::",
            "ops;",
            "rules",
            "checked_",
            "overflowing_",
            "_euclid",
        ] {
            assert!(!l.contains(word), "model.rs:{} names `{word}`: {l}", i + 1);
        }
        let at = src.lines().take(i).map(|l| l.len() + 1).sum::<usize>();
        let inside = (start..boundary).contains(&at);
        assert!(
            inside || !l.contains("Fault"),
            "model.rs:{} names `Fault` outside `fault`: {l}",
            i + 1
        );
    }
}

/// The model reads an `Int`, a `U64` and an `I128` token as the shared rows do: signs, leading
/// zeros, each type's ends and one past them, junk, the input's end, and seeded random digit runs.
#[test]
fn model_reads_int_tokens_as_ops_does() {
    let mut tokens: Vec<String> = [
        "",
        "0",
        "-0",
        "+0",
        "007",
        "+5",
        "-",
        "+",
        "+-5",
        "--5",
        "5a",
        "a5",
        "1e5",
        "0x10",
        "١",
        "18446744073709551615",
        "18446744073709551616",
        "-18446744073709551616",
        "340282366920938463463374607431768211455",
        "340282366920938463463374607431768211456",
        "99999999999999999999999999999999999999999",
    ]
    .map(String::from)
    .to_vec();
    for end in [
        "9223372036854775806",
        "9223372036854775807",
        "9223372036854775808",
        "170141183460469231731687303715884105727",
        "170141183460469231731687303715884105728",
        "170141183460469231731687303715884105729",
    ] {
        for sign in ["", "+", "-", "000", "-000", "+000"] {
            tokens.push(format!("{sign}{end}"));
        }
    }
    let mut g = Gen(7);
    for _ in 0..20_000 {
        let sign = ["", "+", "-"][(g.next() % 3) as usize];
        let digits: String = (0..1 + g.next() % 45)
            .map(|_| char::from(b'0' + (g.next() % 10) as u8))
            .collect();
        let junk = if g.next().is_multiple_of(8) { "x" } else { "" };
        tokens.push(format!("{sign}{digits}{junk}"));
    }
    type Read = fn(Option<&str>) -> Result<V, Fault>;
    let rows: [(Read, Read); 3] = [
        (
            |t| model::read_int(t).map_err(fault),
            |t| ops::int_token(t.unwrap_or("")).map(V::Int),
        ),
        (
            |t| model::read_u64(t).map_err(fault),
            |t| ops::u64_token(t.unwrap_or("")).map(V::U64),
        ),
        (
            |t| model::read_i128(t).map_err(fault),
            |t| ops::i128_token(t.unwrap_or("")).map(|w| V::I128(Box::new(w))),
        ),
    ];
    let mut wrong: Vec<String> = (tokens.iter().map(|t| Some(t.as_str())))
        .chain([None])
        .flat_map(|t| rows.map(|(m, o)| (t, m(t), o(t))))
        .filter(|(_, m, o)| !same(m, o))
        .map(|(t, m, o)| format!("{t:?}: model {m:?}, ops {o:?}"))
        .collect();
    wrong.truncate(20);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
