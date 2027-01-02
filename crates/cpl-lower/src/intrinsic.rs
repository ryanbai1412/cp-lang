//! Intrinsics named as values, each lowered as a fn calling its operation.
use super::*;

/// Intrinsics store operands according to the operation's contract, including
/// when a function value forwards arguments through a generated body.
pub(super) fn operation(op: Intr, mut args: Vec<Arg<Ty>>, site: Site) -> EK<Ty> {
    for (index, arg) in args.iter_mut().enumerate() {
        if let Arg::Value(Passed(mode, _)) = arg {
            *mode = if op.keeps().contains(&index) {
                ByValue::Own
            } else {
                ByValue::Read
            };
        }
    }
    EK::Intr(op, args, site)
}

/// The intrinsics the code lowered so far names as values, each a fn calling its operation.
pub(super) fn value_intrinsics(lw: &mut Lw) -> Vec<Func<Ty>> {
    let mut made = Vec::new();
    for id in std::mem::take(&mut lw.out.intrinsic_values) {
        let fd = lw.items.f(id);
        let Some(op) = fd.intrinsic.and_then(|i| i.op()) else {
            let name = fd.intrinsic.map_or("", |i| i.id()).to_string();
            lw.refuse_item(Unbuilt::Intrinsic { name }, id);
            continue;
        };
        // A receiver is the item's first parameter, as a call through its value passes it.
        let recv = (fd.self_ty.clone())
            .filter(|_| fd.self_mode != SelfMode::None)
            .map(|t| (fd.self_name.clone(), t, fd.self_mode == SelfMode::Mut));
        let formals: Vec<(String, Ty, bool)> = (recv.into_iter())
            .chain(
                fd.params
                    .iter()
                    .map(|p| (p.name.clone(), p.ty.clone(), p.mutable)),
            )
            .collect();
        let locals: Vec<Ty> = formals.iter().map(|f| f.1.clone()).collect();
        let args = (locals.iter().enumerate())
            .map(|(l, ty)| {
                Arg::read(Expr {
                    kind: EK::Copy(Place::Local(l)),
                    ty: ty.clone(),
                    site: 0,
                })
            })
            .collect();
        let call = Expr {
            kind: operation(op, args, 0),
            ty: fd.ret.clone(),
            site: 0,
        };
        let (sites, origins) = fresh_sites();
        let key = FuncKey::Decl(id);
        made.push(Func {
            cpp: None,
            key,
            name: fd.name.clone(),
            params: (0..locals.len()).map(|l| (l, Mode::Read)).collect(),
            n_captures: 0,
            names: formals.iter().map(|f| f.0.clone()).collect(),
            temps: vec![false; formals.len()],
            vars: formals.iter().map(|f| f.2).collect(),
            locals,
            body: vec![Stmt::Return(Some(call))],
            ret: fd.ret.clone(),
            region: None,
            guards: Vec::new(),
            owned_result: false,
            moving: false,
            declared: Vec::new(),
            fast: None,
            written: crate::written(&fd.span),
            sites,
            origins,
            views: Vec::new(),
            lent: Vec::new(),
            drops: Vec::new(),
            maker: None,
            shown: shown_name(lw.items, fd),
        });
    }
    made
}
