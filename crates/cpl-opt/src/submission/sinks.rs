//! A filled buffer whose cells are only overwritten needs one physical
//! cell. Prove this for *every* buffer of the same representation, so
//! forwarding, returning and capturing a buffer cannot hide a reader.
//! Plain records have no storage to release when a cell is overwritten.
use super::*;
use cpl_ty::intr::Intr;

/// Resolve a direct field path. An unknown projection invalidates the proof.
fn buffer<'a>(p: &'a Program, locals: &'a [CTy], place: &Place) -> Option<&'a CTy> {
    let ty = match place {
        Place::Local(i) => &locals[*i],
        Place::Global(i) => &p.globals[*i],
        Place::Field(base, i) => p.structs.get(buffer(p, locals, base)?)?.get(*i)?,
        Place::Slot(..) | Place::Through(_) | Place::Variant(..) | Place::Deref(_) => return None,
        Place::Named(c) => match *c {},
        Place::Walked(g, ..) => match *g {},
    };
    Some(p.rep(ty.unlent()))
}

/// Only a cell lender ending in a direct slot loan can delegate the
/// proof to its callers. Any other slot access counts as a read.
fn slots(f: &mut Func<CTy>, p: &Program, writes_only: bool, observed: &mut BTreeSet<CTy>) -> bool {
    let delegated = writes_only
        && matches!(f.region, Some((Hands::Cell, _)))
        && matches!(f.body.last(), Some(Stmt::LendOut(Place::Slot(base, _)))
            if matches!(buffer(p, &f.locals, base), Some(CTy::Raw(_))));
    let end = f.body.len() - usize::from(delegated);
    let mut known = true;
    visit_places(&mut f.body[..end], &mut |place| {
        let mut at = &*place;
        while let Place::Field(b, _) | Place::Variant(b, _) | Place::Through(b) | Place::Deref(b) =
            at
        {
            at = b;
        }
        if let Place::Slot(base, _) = at {
            if let Some(ty) = buffer(p, &f.locals, base) {
                observed.insert(ty.clone());
            } else {
                known = false;
            }
        }
    });
    known
}

/// Count the region binding and its assignment. No use of the cell
/// remains, even inside the RHS or a nested callback.
fn readers(f: &mut Func<CTy>, reads: &mut [bool]) {
    let uses = local_uses(f.locals.len(), &f.params, &mut f.body);
    borrow::any_stmt(&f.body, &mut |s| {
        if let Stmt::Region {
            target: Target::Inst(j),
            var,
            body,
            ..
        } = s
        {
            reads[*j] |= uses[*var] != 2
                || !matches!(&body[..], [Stmt::Assign(Place::Local(dest), _)] if dest == var);
        }
        false
    });
}

/// Raw operations bypass cell lenders. Only support filled buffers,
/// excluding uninitialized storage and all direct cell operations.
fn buffers(
    f: &Func<CTy>,
    fs: &[Func<CTy>],
    p: &Program,
    filled: &mut BTreeSet<CTy>,
    observed: &mut BTreeSet<CTy>,
) -> bool {
    let mut known = true;
    visit_exprs(&f.body, &mut |e| {
        // The backend substitutes @fast at the call site and skips its body.
        let (op, args) = if let EK::Intr(op, args, _) = &e.kind {
            (*op, args)
        } else if let EK::Call(Target::Inst(i), args, _) = &e.kind {
            let Some(op) = fs[*i].fast else { return };
            (op, args)
        } else {
            return;
        };
        if op == Intr::RawNew
            && matches!(&e.ty, CTy::Raw(t) if matches!(**t, CTy::Struct(..)) && p.plain(t))
        {
            filled.insert(p.rep(&e.ty).clone());
        } else if op == Intr::RawCap {
            observed.insert(p.rep(&e.ty).clone());
        } else if matches!(op, Intr::RawGet | Intr::RawTake | Intr::RawSet) {
            let raw = match args.first() {
                Some(Arg::View(q) | Arg::Lend(q)) => buffer(p, &f.locals, q),
                Some(Arg::Value(x)) => Some(p.rep(x.ty.unlent())),
                None => None,
            };
            if let Some(t @ CTy::Raw(_)) = raw {
                observed.insert(t.clone());
            } else {
                known = false;
            }
        }
    });
    known
}

/// Raw representations for which one cell suffices throughout the final
/// submission. Compute after every call target and region body is fixed.
pub fn write_only(fs: &mut [Func<CTy>], p: &Program) -> BTreeSet<CTy> {
    let mut filled = BTreeSet::new();
    let mut observed = BTreeSet::new();
    let order = cpl_ir::run::CallOrder::new(p, fs).postorder;
    let mut reads = vec![false; fs.len()];
    for &i in &order {
        if !buffers(&fs[i], fs, p, &mut filled, &mut observed) {
            return BTreeSet::new();
        }
        readers(&mut fs[i], &mut reads);
    }
    for i in order {
        if !slots(&mut fs[i], p, !reads[i], &mut observed) {
            return BTreeSet::new();
        }
    }
    filled.retain(|ty| !observed.contains(ty));
    filled
}
