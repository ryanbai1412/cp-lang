//! The std fns declared `= @intrinsic(id)`: what each id is, and the signature the table's
//! primitives must have. The checker reads these; what each operation does is its consumers'.
use crate::prim::PrimOp;
use cpl_ty::intr::{FloatFn, Intr, Rounding};

/// A `Domain` fn's operation on its `Self`, which the checker writes out in place (R04.2.15).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DomainOp {
    Count,
    Nth,
    At,
    Counted,
    Ord,
}

/// What a std fn declared `= @intrinsic(id)` is: an IR operation, or a domain's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Intrinsic {
    Op(Intr),
    Domain(DomainOp),
}

impl Intrinsic {
    /// The row of [`INTRINSICS`] spelled `id`.
    pub fn named(id: &str) -> Option<Intrinsic> {
        INTRINSICS.iter().find(|(n, _)| *n == id).map(|(_, i)| *i)
    }
    /// How `@intrinsic` spells it.
    pub fn id(self) -> &'static str {
        INTRINSICS
            .iter()
            .find(|(_, i)| *i == self)
            .map_or("", |(n, _)| n)
    }
    /// The IR operation it is, unless the checker writes it out.
    pub fn op(self) -> Option<Intr> {
        match self {
            Intrinsic::Op(op) => Some(op),
            Intrinsic::Domain(_) => None,
        }
    }
}

cpl_persist::__if_encode! {
    impl cpl_persist::Encode for Intrinsic {
        fn encode(&self, cx: &mut cpl_persist::EncodeCx) {
            cx.str(self.id());
        }
    }
}

/// An intrinsic reads back by its `@intrinsic` id, so an artifact cannot name one this build
/// lacks.
impl cpl_persist::Decode for Intrinsic {
    fn decode(cx: &mut cpl_persist::DecodeCx<'_>) -> Result<Self, cpl_persist::Bad> {
        let id = cx.str()?;
        Intrinsic::named(id).ok_or_else(|| cx.bad("an intrinsic this build lacks"))
    }
}

/// The parameter and result types an `@intrinsic(id)` fn must have, `|` between the types one
/// accepts, when `id` is one of the table's primitives (R12.14.2).
pub fn entry_sig(id: &str) -> Option<(&'static [&'static str], &'static str)> {
    PrimOp::from_id(id).map(|p| (p.params(), p.result()))
}

/// Whether `ty` is one of `want`, a cell of an entry's signature.
pub fn entry_fits(ty: &cpl_ty::ty::Ty, want: &str) -> bool {
    use cpl_ty::ty::Ty;
    crate::prim::Kind::in_cell(want).any(|k| {
        *ty == match k {
            crate::prim::Kind::Int => Ty::Int,
            crate::prim::Kind::U64 => Ty::U64,
            crate::prim::Kind::I128 => Ty::I128,
            crate::prim::Kind::F64 => Ty::F64,
        }
    })
}

/// Every intrinsic id a std fn's `= @intrinsic(id)` may name, with the operation it is: the one
/// table of them (R12.14.1). The primitives' ids are [`PrimOp`]'s, which the old runtime shares.
pub const INTRINSICS: &[(&str, Intrinsic)] = &[
    ("raw_empty", Intrinsic::Op(Intr::RawEmpty)),
    ("raw_new", Intrinsic::Op(Intr::RawNew)),
    ("raw_get", Intrinsic::Op(Intr::RawGet)),
    ("raw_set", Intrinsic::Op(Intr::RawSet)),
    ("move_out", Intrinsic::Op(Intr::RawTake)),
    ("unset_cells", Intrinsic::Op(Intr::RawCap)),
    ("key_check", Intrinsic::Op(Intr::CheckKey)),
    ("range_check", Intrinsic::Op(Intr::CheckRange)),
    ("value_check", Intrinsic::Op(Intr::CheckVariant)),
    ("char_of", Intrinsic::Op(Intr::CharOf)),
    ("rand_word", Intrinsic::Op(Intr::RandWord)),
    ("read_byte", Intrinsic::Op(Intr::ReadByte)),
    ("read_int", Intrinsic::Op(Intr::ReadInt)),
    ("read_u64", Intrinsic::Op(Intr::ReadU64)),
    ("read_i128", Intrinsic::Op(Intr::ReadI128)),
    ("input_peek", Intrinsic::Op(Intr::PeekByte)),
    ("token_check", Intrinsic::Op(Intr::CheckToken)),
    ("input_check", Intrinsic::Op(Intr::CheckInput)),
    ("input_left", Intrinsic::Op(Intr::InputLeft)),
    ("code_of", Intrinsic::Op(Intr::CodeOf)),
    ("u64_of", Intrinsic::Op(Intr::ToU64)),
    ("int_of_u64", Intrinsic::Op(Intr::FromU64)),
    ("i128_of", Intrinsic::Op(Intr::ToI128)),
    ("int_of_i128", Intrinsic::Op(Intr::FromI128)),
    ("f64_of_i128", Intrinsic::Op(Intr::F64OfI128)),
    ("i128_of_u64", Intrinsic::Op(Intr::I128OfU64)),
    ("u64_of_i128", Intrinsic::Op(Intr::U64OfI128)),
    ("f64_of", Intrinsic::Op(Intr::ToF64)),
    ("f64_bits", Intrinsic::Op(Intr::F64Bits)),
    ("out", Intrinsic::Op(Intr::Out)),
    ("err_out", Intrinsic::Op(Intr::ErrOut)),
    ("fail", Intrinsic::Op(Intr::Fail)),
    ("f64_parse", Intrinsic::Op(Intr::ParseF64)),
    ("flush", Intrinsic::Op(Intr::Flush)),
    ("swap_input", Intrinsic::Op(Intr::SwapInput)),
    (PrimOp::Popcount.id(), Intrinsic::Op(Intr::Popcount)),
    (PrimOp::Abs.id(), Intrinsic::Op(Intr::Abs)),
    (PrimOp::Ctz.id(), Intrinsic::Op(Intr::Ctz)),
    (PrimOp::Clz.id(), Intrinsic::Op(Intr::Clz)),
    (PrimOp::BitWidth.id(), Intrinsic::Op(Intr::BitWidth)),
    (PrimOp::BitCeil.id(), Intrinsic::Op(Intr::BitCeil)),
    (PrimOp::Sqrt.id(), Intrinsic::Op(Intr::Float(FloatFn::Sqrt))),
    (PrimOp::Sin.id(), Intrinsic::Op(Intr::Float(FloatFn::Sin))),
    (PrimOp::Cos.id(), Intrinsic::Op(Intr::Float(FloatFn::Cos))),
    (PrimOp::Tan.id(), Intrinsic::Op(Intr::Float(FloatFn::Tan))),
    (PrimOp::Asin.id(), Intrinsic::Op(Intr::Float(FloatFn::Asin))),
    (PrimOp::Acos.id(), Intrinsic::Op(Intr::Float(FloatFn::Acos))),
    (
        PrimOp::Atan2.id(),
        Intrinsic::Op(Intr::Float(FloatFn::Atan2)),
    ),
    (
        PrimOp::Hypot.id(),
        Intrinsic::Op(Intr::Float(FloatFn::Hypot)),
    ),
    (PrimOp::Exp.id(), Intrinsic::Op(Intr::Float(FloatFn::Exp))),
    (PrimOp::Ln.id(), Intrinsic::Op(Intr::Float(FloatFn::Ln))),
    (
        PrimOp::Floor.id(),
        Intrinsic::Op(Intr::ToInt(Rounding::Floor)),
    ),
    (
        PrimOp::Ceil.id(),
        Intrinsic::Op(Intr::ToInt(Rounding::Ceil)),
    ),
    (
        PrimOp::Round.id(),
        Intrinsic::Op(Intr::ToInt(Rounding::Round)),
    ),
    (
        PrimOp::Trunc.id(),
        Intrinsic::Op(Intr::ToInt(Rounding::Trunc)),
    ),
    ("dom_count", Intrinsic::Domain(DomainOp::Count)),
    ("dom_nth", Intrinsic::Domain(DomainOp::Nth)),
    ("dom_at", Intrinsic::Domain(DomainOp::At)),
    ("dom_counted", Intrinsic::Domain(DomainOp::Counted)),
    ("dom_ord", Intrinsic::Domain(DomainOp::Ord)),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_intrinsic_persists_as_its_id_and_reads_back_only_if_known() {
        for (id, i) in INTRINSICS {
            let bytes = cpl_persist::single(*i).expect("encodes");
            assert_eq!(cpl_persist::read_single(&bytes), Ok(Some(*i)), "{id}");
        }
        let bytes = cpl_persist::single(String::from("no_such_intrinsic")).expect("encodes");
        assert!(cpl_persist::read_single::<Intrinsic>(&bytes).is_err());
    }
}
