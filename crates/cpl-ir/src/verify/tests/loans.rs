//! Loan lifetime fixtures for the structured availability analysis.
use super::*;

fn lending(between: Vec<Stmt<CTy>>) -> Func<CTy> {
    let mut body = vec![set(0), Stmt::Let(1, e(EK::Copy(Place::Local(0)), CTy::Int))];
    body.extend(between);
    body.push(read_local(1));
    let mut f = func(vec![CTy::Int, CTy::Int, CTy::Bool], body, CTy::Unit);
    f.params.push((2, Mode::Read));
    f.lent = vec![false, true, false];
    f
}

pub(super) fn set(l: usize) -> Stmt<CTy> {
    Stmt::Let(l, e(EK::Int(1), CTy::Int))
}

pub(super) fn outlived(between: Vec<Stmt<CTy>>) -> Vec<Rule> {
    broken(&lending(between), Stage::Raw, &[Callee::default()], 0, &[])
}

/// A lent local is its source's storage: the source stays as it was until the last read.
#[test]
fn a_loan_ends_where_its_source_is_written_moved_or_released() {
    let source = || Place::Local(0);
    let cond = || e(EK::Copy(Place::Local(2)), CTy::Bool);
    assert!(outlived(vec![]).is_empty());
    assert!(outlived(vec![read_local(0)]).is_empty());
    // Invalidate only after evaluating the arguments, even with the mutable one first.
    let mut last_use = lending(vec![]);
    last_use.body.pop();
    let args = vec![
        Arg::Lend(source()),
        Arg::Value(e(EK::Copy(Place::Local(1)), CTy::Int)),
    ];
    last_use
        .body
        .push(Stmt::Expr(e(EK::Call(Target::Inst(0), args, 0), CTy::Unit)));
    assert!(broken(&last_use, Stage::Raw, &[Callee::default()], 0, &[]).is_empty());
    let kills: Vec<Stmt<CTy>> = vec![
        set(0),
        Stmt::Assign(source(), e(EK::Int(2), CTy::Int)),
        Stmt::Assign(Place::Field(Box::new(source()), 0), e(EK::Int(2), CTy::Int)),
        Stmt::Drop(source()),
        Stmt::LendOut(source()),
        Stmt::Expr(e(EK::Move(source()), CTy::Int)),
        Stmt::Expr(e(
            EK::Call(Target::Inst(0), vec![Arg::Lend(source())], 0),
            CTy::Unit,
        )),
    ];
    for kill in kills {
        let said = outlived(vec![kill.clone()]);
        assert!(said.contains(&Rule::LoanOutlived), "{kill:?}: {said:?}");
        // On one path is enough; a path that leaves before the read is not one.
        let one_arm = Stmt::If(cond(), vec![kill.clone()], vec![]);
        assert!(outlived(vec![one_arm]).contains(&Rule::LoanOutlived));
        let leaves = Stmt::If(cond(), vec![kill.clone(), Stmt::Return(None)], vec![]);
        assert!(!outlived(vec![leaves]).contains(&Rule::LoanOutlived));
        // A loan taken again after the write is a new one.
        let again = Stmt::Let(1, e(EK::Copy(source()), CTy::Int));
        assert!(!outlived(vec![kill, set(0), again]).contains(&Rule::LoanOutlived));
    }
}

/// A loan follows the fields it names, other lent locals, and a loop's next turn.
#[test]
fn a_loan_follows_fields_lent_locals_and_loops() {
    let field = |i| Place::Field(Box::new(Place::Local(0)), i);
    let write = |p| Stmt::Assign(p, e(EK::Int(2), CTy::Int));
    let of_field = |between: Vec<Stmt<CTy>>| {
        let mut f = lending(between);
        f.body[1] = Stmt::Let(1, e(EK::Copy(field(0)), CTy::Int));
        broken(&f, Stage::Raw, &[Callee::default()], 0, &[])
    };
    assert!(of_field(vec![write(field(1))]).is_empty());
    assert_eq!(of_field(vec![write(field(0))]), [Rule::LoanOutlived]);
    assert_eq!(of_field(vec![set(0)]), [Rule::LoanOutlived]);
    let deeper = Place::Field(Box::new(field(0)), 3);
    assert_eq!(of_field(vec![write(deeper)]), [Rule::LoanOutlived]);

    // Local 3 is lent from lent local 1: it is a loan of local 0.
    let mut through = lending(vec![
        Stmt::Let(3, e(EK::Copy(Place::Local(1)), CTy::Int)),
        set(0),
        read_local(3),
    ]);
    through.body.pop();
    through.locals.push(CTy::Int);
    through.lent.push(true);
    assert_eq!(
        broken(&through, Stage::Raw, &[Callee::default()], 0, &[]),
        [Rule::LoanOutlived]
    );
    // Writing a lent local itself ends nothing: it only takes another loan.
    assert!(outlived(vec![Stmt::Let(1, e(EK::Int(0), CTy::Int))]).is_empty());
    // Region entry binds a fresh item even when the prior loan was stale.
    assert!(outlived(vec![set(0), region(true, vec![read_local(1)])]).is_empty());
    // A generator need not run, so the prior loan can still reach the read.
    assert_eq!(
        outlived(vec![set(0), region(false, vec![])]),
        [Rule::LoanOutlived]
    );

    // The write at the end of a turn reaches the read at the start of the next.
    let mut looped = lending(vec![]);
    let read = looped.body.pop().unwrap();
    let stop = Stmt::If(
        e(EK::Copy(Place::Local(2)), CTy::Bool),
        vec![Stmt::Break],
        vec![],
    );
    looped
        .body
        .push(Stmt::Loop(vec![read, stop, set(0)], vec![], 0));
    assert_eq!(
        broken(&looped, Stage::Raw, &[Callee::default()], 0, &[]),
        [Rule::LoanOutlived]
    );
}

#[test]
fn a_reborrow_keeps_both_possible_owners_after_the_first_loan_is_rebound() {
    let borrow = |to, from| Stmt::Let(to, e(EK::Copy(Place::Local(from)), CTy::Int));
    for owner in [0, 3, 4] {
        let mut f = lending(vec![
            set(3),
            set(4),
            Stmt::If(
                e(EK::Copy(Place::Local(2)), CTy::Bool),
                vec![borrow(1, 3)],
                vec![],
            ),
            borrow(5, 1),
            borrow(1, 4),
            set(owner),
            read_local(5),
        ]);
        f.body.pop();
        f.locals.extend([CTy::Int, CTy::Int, CTy::Int]);
        f.lent.extend([false, false, true]);
        let rules = broken(&f, Stage::Raw, &[], 0, &[]);
        if owner == 4 {
            assert!(rules.is_empty(), "{rules:?}");
        } else {
            assert_eq!(rules, [Rule::LoanOutlived]);
        }
    }
}
