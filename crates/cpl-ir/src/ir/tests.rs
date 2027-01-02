use super::*;

impl IrStage for () {
    type Value = Expr<()>;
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

/// A read of a block's places sees what the rewriting visit sees, in the same order.
#[test]
fn reading_places_sees_what_visiting_them_sees() {
    let e = |kind| Expr {
        kind,
        ty: Ty::Param(0),
        site: Site::default(),
    };
    let slot = Place::Slot(Box::new(Place::Field(Box::new(Place::Local(1)), 0)), 2);
    let call = EK::<Ty>::Call(
        Target::Value(Box::new(e(EK::Copy(Place::Global(3))))),
        vec![
            Arg::View(slot.clone()),
            Arg::Lend(Place::Local(4)),
            Arg::read(e(EK::Move(Place::Local(5)))),
        ],
        Site::default(),
    );
    let mut b = vec![
        Stmt::Let(0, e(call)),
        Stmt::Assign(slot.clone(), e(EK::Tag(Place::Local(6)))),
        Stmt::If(
            e(EK::Lent(Place::Local(7))),
            vec![Stmt::Drop(Place::Local(8))],
            vec![Stmt::LendOut(Place::Local(9))],
        ),
        Stmt::Region {
            target: Target::Value(Box::new(e(EK::Copy(Place::Global(10))))),
            args: vec![Arg::View(Place::Local(11))],
            var: 12,
            lend: false,
            bound: false,
            body: vec![Stmt::Return(Some(e(EK::AddrOf(slot))))],
            site: Site::default(),
            body_site: Site::default(),
        },
    ];
    let mut read = Vec::new();
    read_places(&b, &mut |p| read.push(p.clone()));
    let mut visited = Vec::new();
    visit_places(&mut b, &mut |p| visited.push(p.clone()));
    assert_eq!(read, visited);
    assert_eq!(read.len(), 17);
}
