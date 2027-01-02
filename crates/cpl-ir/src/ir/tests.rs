use super::*;

impl IrStage for () {
    type Named = NoNamed;
    type Walk = NoWalk;
    type Kept = NoKept;
}

/// Taking a local's address lets a call write it, but is no write of the local itself.
#[test]
fn an_address_is_a_write_only_through_a_call() {
    let lent = |l| Expr {
        kind: EK::<()>::Lent(Place::Local(l)),
        ty: (),
        site: Site::default(),
    };
    let b = vec![Stmt::Expr(lent(0)), Stmt::Assign(Place::Local(1), lent(2))];
    assert!(writes(&b, 0) && addressed(&b, 0) && !sets(&b, 0));
    assert!(writes(&b, 1) && !addressed(&b, 1) && sets(&b, 1));
    assert!(!writes(&b, 3) && !sets(&b, 3));
}

/// A walk's body is part of its block: a write in it writes the block's local, and the
/// walked field it reads is a place of the block (check.md 5.3a).
#[test]
fn a_walks_body_is_read_as_part_of_its_block() {
    let field = Place::Walked(Walks, Box::new(Place::Local(0)), 0);
    let read = Expr {
        kind: EK::<Ty>::Copy(field.clone()),
        ty: Ty::Walked(Box::new(Ty::Param(0)), 0),
        site: Site::default(),
    };
    let body = vec![Stmt::Assign(Place::Local(1), read)];
    let (gen, walk, of) = (Walks, 0, Ty::Param(0));
    let mut b = vec![Stmt::Walk {
        gen,
        walk,
        of,
        body,
    }];
    assert!(writes(&b, 1) && sets(&b, 1) && !sets(&b, 0));
    let mut seen = Vec::new();
    visit_places(&mut b, &mut |p| seen.push(p.clone()));
    assert!(seen.contains(&field));
}

/// The fn value a walk goes through is read from a place, so a visitor that renames or counts
/// places must reach it.
#[test]
fn a_walks_callable_is_read_from_its_places() {
    let callable = Expr {
        kind: EK::<Ty>::Copy(Place::Global(3)),
        ty: Ty::Param(0),
        site: Site::default(),
    };
    let mut b = vec![Stmt::Region {
        target: Target::Value(Box::new(callable)),
        args: Vec::new(),
        var: 0,
        lend: false,
        bound: false,
        body: Vec::new(),
        site: Site::default(),
        body_site: Site::default(),
    }];
    let mut seen = Vec::new();
    visit_places(&mut b, &mut |p| seen.push(p.clone()));
    assert_eq!(seen, [Place::Global(3), Place::Local(0)]);
}
