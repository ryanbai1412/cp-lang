use super::*;

/// `0..P` of `Mod<P>` instanced at `P = 7` is the range `0..=6`; an end still a parameter
/// keeps the other end's constant as a literal.
#[test]
fn a_constant_argument_ends_a_range_as_a_literal() {
    let ends = |lo, hi| Ty::RangeEnds {
        lo,
        hi,
        inclusive: false,
    };
    let p = |i| End::Of(Box::new(Ty::Param(i)));
    let seven = [Ty::Const(ConstArg::Int(7)), Ty::Param(1)];
    let sub = Subst {
        tys: &seven,
        sets: &[],
    };
    assert_eq!(sub.ty(&ends(End::Lit(0), p(0))), Ty::Range(0, 6));
    assert_eq!(sub.ty(&ends(p(0), p(1))), ends(End::Lit(7), p(1)));
}

/// A lambda's id reads back from its printed form, whichever body owns it.
#[test]
fn a_lambda_id_reads_back_what_it_prints() {
    let no = crate::ids::ItemNo(5);
    let ids = [
        (BodyOf::Top(no), "t5:2:3"),
        (BodyOf::Fn(FnId(no)), "5:2:3"),
        (BodyOf::Const(no), "c5:2:3"),
    ];
    for (owner, text) in ids {
        let id = LambdaId {
            owner,
            copy: 2,
            n: 3,
        };
        assert_eq!(format!("{id:?}"), format!("LambdaId({text})"));
        assert_eq!(text.parse::<LambdaId>(), Ok(id), "{text}");
    }
}

#[test]
fn a_fn_value_holds_an_address_and_is_copied() {
    let fields = |t: &Ty| match t {
        Ty::Struct(StructId(crate::ids::ItemNo(0)), ..) => {
            vec![Ty::Int, Ty::Fn(vec![], Box::new(Ty::Int), SetTy::Var(0))]
        }
        Ty::Struct(..) => vec![Ty::Raw(Box::new(Ty::Int))],
        _ => vec![],
    };
    let with_fn = Ty::Struct(StructId(crate::ids::ItemNo(0)), vec![], vec![]);
    let with_raw = Ty::Struct(StructId(crate::ids::ItemNo(1)), vec![], vec![]);
    assert_eq!(Ty::Int.holds(&fields), Holds::Nothing);
    assert_eq!(with_fn.holds(&fields), Holds::Address);
    assert!(with_fn.copied(&fields));
    assert_eq!(with_raw.holds(&fields), Holds::Storage);
    assert!(!with_raw.copied(&fields) && !Ty::Param(0).copied(&fields));
}

#[test]
fn shared_layouts_are_read_once_and_a_cycle_does_not_prove_copy() {
    let record = |n| Ty::Struct(StructId(crate::ids::ItemNo(n)), vec![], vec![]);
    let reads = std::cell::Cell::new(0);
    let fields = |t: &Ty| {
        reads.set(reads.get() + 1);
        if *t == record(0) {
            vec![record(1), record(1)]
        } else {
            vec![Ty::Int]
        }
    };
    assert!(record(0).copied(&fields));
    assert_eq!(reads.get(), 2);
    assert!(!record(0).copied(&|_| vec![record(1)]));
}
