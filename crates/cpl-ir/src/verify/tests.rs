//! Each stage's verifier passes a fn that keeps its contract and fails one IR built to break it.
use super::*;
use crate::ids::ItemId;

fn e<T: IrStage>(kind: EK<T>, ty: T) -> Expr<T> {
    Expr { kind, ty, site: 0 }
}

fn func<T: IrStage>(locals: Vec<T>, body: Vec<Stmt<T>>, ret: T) -> Func<T> {
    Func {
        cpp: None,
        key: FuncKey::Main,
        name: "t".into(),
        params: vec![],
        n_captures: 0,
        maker: None,
        locals,
        names: vec![],
        vars: vec![],
        temps: vec![],
        views: vec![],
        lent: Vec::new(),
        drops: vec![],
        body,
        ret,
        region: None,
        written: false,
        sites: vec![
            ItemId::file(crate::ids::FileId::new("m"), "m".into()).at(cpl_diag::Span::new(0, 0))
        ],
        origins: vec![0],
        shown: "t".into(),
        guards: Vec::new(),
        owned_result: false,
        moving: false,
        declared: Vec::new(),
        fast: None,
    }
}

/// `let x = 1; return x`.
fn kept<T: IrStage + Clone>(int: T) -> Func<T> {
    let body = vec![
        Stmt::Let(0, e(EK::Int(1), int.clone())),
        Stmt::Return(Some(e(EK::Copy(Place::Local(0)), int.clone()))),
    ];
    func(vec![int.clone()], body, int)
}

#[test]
fn a_fn_keeping_its_contract_passes_every_stage() {
    assert_eq!(
        check(&kept(Ty::Int), Stage::Generic, &[], 0),
        Vec::<String>::new()
    );
    for s in [
        Stage::Instances,
        Stage::Raw,
        Stage::Canonical,
        Stage::Optimized,
    ] {
        assert_eq!(
            check(&kept(CTy::Int), s, &[Callee::default()], 0),
            Vec::<String>::new(),
            "{s:?}"
        );
    }
}

#[test]
fn every_stage_refuses_a_local_read_before_it_is_set() {
    let mut f = kept(CTy::Int);
    f.body.remove(0);
    for s in [
        Stage::Instances,
        Stage::Raw,
        Stage::Canonical,
        Stage::Optimized,
    ] {
        assert!(!check(&f, s, &[Callee::default()], 0).is_empty(), "{s:?}");
    }
    let mut g = kept(Ty::Int);
    g.body.remove(0);
    assert!(!check(&g, Stage::Generic, &[], 0).is_empty());
}

/// An untyped part's trap is a check that always fails: what follows it never runs, so a
/// read there of a local it would have set is no violation.
#[test]
fn nothing_after_an_untyped_trap_is_read_before_it_is_set() {
    let mut g = kept(Ty::Int);
    g.body[0] = Stmt::Check {
        kind: CheckKind::Untyped,
        cond: e(EK::Bool(false), Ty::Bool),
        msg: "untyped".into(),
        site: 0,
    };
    assert_eq!(check(&g, Stage::Generic, &[], 0), Vec::<String>::new());
}

#[test]
fn an_instance_holding_an_error_type_is_named() {
    let bad = kept(CTy::Lent(Box::new(CTy::Error)));
    let named = error_typed(
        &[kept(CTy::Int), bad],
        &[Callee::default(), Callee::default()],
        0,
    );
    assert_eq!(named, vec!["t: local 0 Lent(Error)".to_string()]);
}

#[test]
fn generic_ir_refuses_an_unsolved_type_and_a_chosen_lend() {
    let mut f = kept(Ty::Int);
    f.locals[0] = Ty::Var(0);
    assert!(!check(&f, Stage::Generic, &[], 0).is_empty());
    let mut f = kept(Ty::Int);
    f.body
        .push(Stmt::Expr(e(EK::Lent(Place::Local(0)), Ty::Int)));
    assert!(!check(&f, Stage::Generic, &[], 0).is_empty());
}

#[test]
fn instances_refuse_a_call_that_names_no_instance() {
    let mut f = kept(CTy::Int);
    f.body.insert(
        0,
        Stmt::Expr(e(EK::Call(Target::Case, vec![], 0), CTy::Unit)),
    );
    assert!(!check(&f, Stage::Instances, &[Callee::default()], 0).is_empty());
    let mut f = kept(CTy::Int);
    f.body.insert(
        0,
        Stmt::Expr(e(EK::Call(Target::Inst(3), vec![], 0), CTy::Unit)),
    );
    assert!(!check(&f, Stage::Instances, &[Callee::default()], 0).is_empty());
}

#[test]
fn raw_ir_refuses_a_passed_place_left_unsettled() {
    let mut f = kept(CTy::Int);
    f.body.insert(
        1,
        Stmt::Expr(e(EK::Pass(Place::Local(0), true, 0), CTy::Int)),
    );
    assert_eq!(
        check(&f, Stage::Instances, &[Callee::default()], 0),
        Vec::<String>::new()
    );
    assert!(!check(&f, Stage::Raw, &[Callee::default()], 0).is_empty());
}

#[test]
fn a_call_inside_an_expression_is_refused_but_an_operator() {
    let call = e(EK::Call(Target::Inst(0), vec![], 0), CTy::Int);
    let mut f = kept(CTy::Int);
    f.body
        .insert(0, Stmt::Let(0, e(EK::MakeStruct(vec![call]), CTy::Int)));
    for s in [Stage::Instances, Stage::Raw, Stage::Canonical] {
        assert!(!check(&f, s, &[Callee::default()], 0).is_empty(), "{s:?}");
    }
    assert_eq!(
        check(
            &f,
            Stage::Canonical,
            &[Callee {
                fast: true,
                ..Callee::default()
            }],
            0
        ),
        Vec::<String>::new(),
        "an operator"
    );
}

#[test]
fn optimized_ir_refuses_a_check_left_out_with_no_proof() {
    let mut canon = kept(CTy::Int);
    canon.body.insert(
        1,
        Stmt::Check {
            kind: CheckKind::Assert,
            cond: e(EK::Bool(true), CTy::Bool),
            msg: String::new(),
            site: 0,
        },
    );
    let opt = kept(CTy::Int);
    assert!(!accounted(0, &canon, &opt, &[]).is_empty());
    let proof = Proved {
        func: 0,
        kind: CheckKind::Assert,
        site: 0,
    };
    let one = std::slice::from_ref(&proof);
    assert!(accounted(0, &canon, &opt, one).is_empty());

    // Two checks can share a site, especially in generated code (site zero).
    let mut two = canon.clone();
    two.body.insert(1, canon.body[1].clone());
    assert_eq!(accounted(0, &two, &opt, one).len(), 1);
    assert!(accounted(0, &two, &canon, one).is_empty());
    assert_eq!(accounted(1, &two, &opt, one).len(), 2);
    two.body[1] = Stmt::If(
        e(EK::Bool(true), CTy::Bool),
        vec![],
        vec![canon.body[1].clone()],
    );
    assert_eq!(accounted(0, &two, &opt, one).len(), 1);
    assert!(accounted(0, &two, &opt, &[proof.clone(), proof]).is_empty());
}

/// After ownership a lent or viewed param is the caller's: its frame never releases it.
#[test]
fn raw_ir_refuses_a_frame_releasing_a_param_it_views() {
    let mut f = kept(CTy::Int);
    f.params = vec![(0, Mode::Read)];
    f.views = vec![true];
    f.drops = vec![0];
    assert!(!check(&f, Stage::Raw, &[Callee::default()], 0).is_empty());
    f.views = vec![false];
    assert_eq!(
        check(&f, Stage::Raw, &[Callee::default()], 0),
        Vec::<String>::new()
    );
    f.params = vec![(0, Mode::Mut)];
    assert!(!check(&f, Stage::Raw, &[Callee::default()], 0).is_empty());
}

/// After ownership a view goes only to a param the callee views; one it owns takes a copy.
#[test]
fn raw_ir_refuses_a_view_given_to_an_owned_param() {
    let call = |arg| {
        let body = vec![
            Stmt::Let(0, e(EK::Int(1), CTy::Int)),
            Stmt::Expr(e(EK::Call(Target::Inst(0), vec![arg], 0), CTy::Unit)),
            Stmt::Return(Some(e(EK::Copy(Place::Local(0)), CTy::Int))),
        ];
        func(vec![CTy::Int], body, CTy::Int)
    };
    let owns = Callee {
        views: vec![false],
        ..Callee::default()
    };
    let views = Callee {
        views: vec![true],
        ..Callee::default()
    };
    let viewed = call(Arg::View(Place::Local(0)));
    assert!(!check(&viewed, Stage::Raw, std::slice::from_ref(&owns), 0).is_empty());
    assert_eq!(
        check(&viewed, Stage::Raw, &[views], 0),
        Vec::<String>::new()
    );
    let copied = call(Arg::Value(e(EK::Copy(Place::Local(0)), CTy::Int)));
    assert_eq!(check(&copied, Stage::Raw, &[owns], 0), Vec::<String>::new());
}

/// A call gives each param a value of the param's type: an instance picked for other marks is
/// refused before a backend runs it.
#[test]
fn instances_refuse_an_argument_not_of_its_params_type() {
    let mut callee = kept(CTy::Int);
    callee.params = vec![(0, Mode::Read)];
    callee.views = vec![false];
    let call = |t: CTy| {
        let arg = Arg::Value(e(EK::Int(1), t));
        let body = vec![Stmt::Expr(e(
            EK::Call(Target::Inst(0), vec![arg], 0),
            CTy::Int,
        ))];
        func(vec![], body, CTy::Unit)
    };
    let ok = instances(&[callee.clone(), call(CTy::Int)], Stage::Raw, &[]);
    assert!(
        ok.is_empty(),
        "{:?}",
        ok.iter().map(|m| &m.text).collect::<Vec<_>>()
    );
    let lent = CTy::Lent(Box::new(CTy::Int));
    assert_eq!(instances(&[callee, call(lent)], Stage::Raw, &[]).len(), 1);
}

/// A viewed global fills a param of its own type: a `[D]1..=1e9` global viewed where `[D]Int` is
/// wanted is refused, not passed to a backend that reads its narrow cells as wide ones.
#[test]
fn instances_refuse_a_viewed_global_not_of_its_params_type() {
    let mut callee = kept(CTy::Int);
    callee.params = vec![(0, Mode::Read)];
    callee.views = vec![true];
    let fs = [callee, caller(vec![Arg::View(Place::Global(0))], CTy::Int)];
    let typed = |g: CTy| {
        let bad = instances(&fs, Stage::Raw, &[g]);
        bad.into_iter().map(|m| m.text).collect::<Vec<_>>()
    };
    assert_eq!(typed(CTy::Int), Vec::<String>::new());
    let narrow = typed(CTy::Range(1, 10));
    assert!(
        narrow.len() == 1 && narrow[0].contains("[argument-type]"),
        "{narrow:?}"
    );
}

#[test]
fn a_view_can_only_widen_the_cell_within_its_storage() {
    let array = |key, lo, hi| {
        CTy::Struct(
            crate::ty::StructId(crate::ids::ItemNo(0)),
            crate::prog::StructArgs::new([key, CTy::Range(lo, hi)].into(), 2),
            vec![],
        )
    };
    let small = array(CTy::Int, 0, 49);
    let large = array(CTy::Int, 0, 99);
    assert!(small.views_as(&large));
    assert!(!large.views_as(&small));
    assert!(!small.views_as(&array(CTy::Bool, 0, 99)));
    assert!(!small.views_as(&array(CTy::Int, 0, 256)));
    assert!(!small.views_as(&array(CTy::Int, -1, 99)));
}

#[test]
fn instances_refuse_a_call_or_return_not_of_the_result_type() {
    let lent = CTy::Lent(Box::new(CTy::Int));
    let call = |t: CTy| {
        let body = vec![Stmt::Expr(e(EK::Call(Target::Inst(0), vec![], 0), t))];
        func(vec![], body, CTy::Unit)
    };
    let ok = instances(&[kept(CTy::Int), call(CTy::Int)], Stage::Raw, &[]);
    assert!(
        ok.is_empty(),
        "{:?}",
        ok.iter().map(|m| &m.text).collect::<Vec<_>>()
    );
    assert_eq!(
        instances(&[kept(CTy::Int), call(lent.clone())], Stage::Raw, &[]).len(),
        1
    );
    let mut wrong = kept(CTy::Int);
    wrong.ret = lent;
    assert_eq!(instances(&[wrong], Stage::Raw, &[]).len(), 1);
}

/// `kept` with a value parameter's read first.
fn read<T: IrStage + Clone>(t: T) -> Func<T> {
    let mut f = kept(t);
    f.body.insert(
        0,
        Stmt::Expr(e(EK::TypeValue(f.ret.clone()), f.ret.clone())),
    );
    f
}

/// A value parameter's read is generic IR's until link gives it its constant; an instance
/// keeping it, or a constant argument check left as written, is refused.
#[test]
fn a_value_parameters_read_is_gone_after_link() {
    assert!(check(&read(Ty::Param(0)), Stage::Generic, &[], 0).is_empty());
    assert!(!check(&read(CTy::Int), Stage::Instances, &[], 0).is_empty());
    let at = ItemId::file(crate::ids::FileId::new("m"), "m".into()).at(cpl_diag::Span::new(0, 0));
    let mut f = kept(Ty::Int);
    f.locals[0] = Ty::Struct(
        crate::ty::StructId(crate::ids::ItemNo(0)),
        vec![Ty::Const(ConstArg::At(at))],
        vec![],
    );
    assert!(!check(&f, Stage::Generic, &[], 0).is_empty());
}

/// `f` with `s` first.
fn first<T: IrStage>(mut f: Func<T>, s: Stmt<T>) -> Func<T> {
    f.body.insert(0, s);
    f
}

/// A call of instance 0 typed `t`, given `args`, as a fn of nothing else.
fn caller(args: Vec<Arg<CTy>>, t: CTy) -> Func<CTy> {
    let body = vec![Stmt::Expr(e(EK::Call(Target::Inst(0), args, 0), t))];
    func(vec![], body, CTy::Unit)
}

/// The rules an IR built to break `rule`, and only it, breaks. The match has no wildcard:
/// a new rule does not compile until it has its fixture (check `ir.seeded-invalid`).
fn fixture(rule: Rule) -> Vec<Rule> {
    let one = [Callee::default()];
    let raw = |f: &Func<CTy>, stage, callees: &[Callee]| broken(f, stage, callees, 0, &[]);
    let between = |fs: &[Func<CTy>]| {
        let cs = callees(fs);
        broken(fs.last().unwrap(), Stage::Raw, &cs, 0, fs)
    };
    let int = || kept(CTy::Int);
    match rule {
        Rule::TypeForbidden => {
            let mut f = kept(Ty::Int);
            f.locals[0] = Ty::Var(0);
            broken(&f, Stage::Generic, &[], 0, &[])
        }
        Rule::LocalUnknown => raw(
            &first(int(), Stmt::Let(5, e(EK::Int(1), CTy::Int))),
            Stage::Raw,
            &one,
        ),
        Rule::SiteUnknown => {
            let x = Expr {
                kind: EK::Int(1),
                ty: CTy::Int,
                site: 9,
            };
            raw(&first(int(), Stmt::Expr(x)), Stage::Raw, &one)
        }
        Rule::CapturesOverParams => {
            let mut f = int();
            f.n_captures = 1;
            raw(&f, Stage::Raw, &one)
        }
        Rule::ReleasesLentParam => {
            let mut f = int();
            (f.params, f.drops) = (vec![(0, Mode::Mut)], vec![0]);
            raw(&f, Stage::Raw, &one)
        }
        Rule::EarlyOwnership => {
            let mut f = kept(Ty::Int);
            f.body
                .push(Stmt::Expr(e(EK::Lent(Place::Local(0)), Ty::Int)));
            broken(&f, Stage::Generic, &[], 0, &[])
        }
        Rule::ReturnType => {
            let mut f = int();
            f.ret = CTy::Lent(Box::new(CTy::Int));
            between(&[f])
        }
        Rule::YieldType => {
            let mut f = func(
                vec![],
                vec![Stmt::Yield(e(EK::Int(1), CTy::Int))],
                CTy::Unit,
            );
            f.region = Some((Hands::Lent, CTy::Bool));
            between(&[f])
        }
        Rule::RegionItem => {
            let mut producer = func(vec![], vec![], CTy::Unit);
            producer.region = Some((Hands::Lent, CTy::Bool));
            let region = Stmt::Region {
                target: Target::Inst(0),
                args: vec![],
                var: 0,
                lend: false,
                bound: false,
                body: vec![],
                site: 0,
                body_site: 0,
            };
            between(&[producer, first(int(), region)])
        }
        Rule::StrayBreak => raw(&first(int(), Stmt::Break), Stage::Raw, &one),
        Rule::UnsettledPass => {
            let mut f = int();
            let pass = e(EK::Pass(Place::Local(0), true, 0), CTy::Int);
            f.body.insert(1, Stmt::Expr(pass));
            raw(&f, Stage::Raw, &one)
        }
        Rule::NestedCall => {
            let call = e(EK::Call(Target::Inst(0), vec![], 0), CTy::Int);
            let make = e(EK::MakeStruct(vec![call]), CTy::Int);
            raw(&first(int(), Stmt::Let(0, make)), Stage::Canonical, &one)
        }
        Rule::ValueCall => {
            let g = Box::new(e(EK::Int(1), CTy::Int));
            let call = e(EK::CallValue(g, vec![], 0), CTy::Unit);
            raw(&first(int(), Stmt::Expr(call)), Stage::Canonical, &one)
        }
        Rule::ValueParamRead => raw(&read(CTy::Int), Stage::Instances, &[]),
        Rule::ViewToOwner => {
            let owns = Callee {
                views: vec![false],
                ..Callee::default()
            };
            let f = first(
                caller(vec![Arg::View(Place::Local(0))], CTy::Unit),
                Stmt::Let(0, e(EK::Int(1), CTy::Int)),
            );
            let f = Func {
                locals: vec![CTy::Int],
                ..f
            };
            raw(&f, Stage::Raw, &[owns])
        }
        Rule::ArgumentType => {
            let mut callee = int();
            (callee.params, callee.views) = (vec![(0, Mode::Read)], vec![false]);
            let lent = CTy::Lent(Box::new(CTy::Int));
            between(&[
                callee,
                caller(vec![Arg::Value(e(EK::Int(1), lent))], CTy::Int),
            ])
        }
        Rule::ResultType => between(&[int(), caller(vec![], CTy::Lent(Box::new(CTy::Int)))]),
        Rule::UnlinkedCall => {
            let call = e(EK::Call(Target::Case, vec![], 0), CTy::Unit);
            raw(&first(int(), Stmt::Expr(call)), Stage::Instances, &one)
        }
        Rule::EarlyInstance => {
            let call = e(EK::Call(Target::Inst(0), vec![], 0), Ty::Unit);
            broken(
                &first(kept(Ty::Int), Stmt::Expr(call)),
                Stage::Generic,
                &[],
                0,
                &[],
            )
        }
        Rule::InstanceUnknown => {
            let call = e(EK::Call(Target::Inst(3), vec![], 0), CTy::Unit);
            raw(&first(int(), Stmt::Expr(call)), Stage::Instances, &one)
        }
        Rule::ReadBeforeSet => {
            let mut f = int();
            f.body.remove(0);
            raw(&f, Stage::Raw, &one)
        }
        Rule::ReadAfterRelease => {
            let mut f = int();
            f.body.insert(1, Stmt::Drop(Place::Local(0)));
            raw(&f, Stage::Raw, &one)
        }
        Rule::LoanOutlived => loans::outlived(vec![loans::set(0)]),
        Rule::GlobalUnknown => {
            let read = e(EK::Copy(Place::Global(2)), CTy::Int);
            raw(&first(int(), Stmt::Expr(read)), Stage::Raw, &one)
        }
        Rule::UnnumberedConst => {
            let c = Place::Named(crate::whole::Named::Const(crate::ids::ItemNo(0)));
            let f = first(kept(Ty::Int), Stmt::Expr(e(EK::Copy(c), Ty::Int)));
            broken(&f, Stage::Instances, &[], 0, &[])
        }
        Rule::UnprovedCheck => {
            let assert = Stmt::Check {
                kind: CheckKind::Assert,
                cond: e(EK::Bool(true), CTy::Bool),
                msg: String::new(),
                site: 0,
            };
            let said = accounted(0, &first(int(), assert), &int(), &[]);
            let id = format!("[{}]", Rule::UnprovedCheck.id());
            (said.iter().filter(|s| s.ends_with(&id)))
                .map(|_| Rule::UnprovedCheck)
                .collect()
        }
    }
}

/// Check `ir.seeded-invalid`: each fixture is refused by exactly the rule it names, so a
/// rule that stops firing, or fires on IR another rule owns, fails here.
#[test]
fn each_seeded_invalid_fixture_breaks_exactly_its_rule() {
    let wrong: Vec<String> = (Rule::ALL.iter())
        .map(|&r| (r, fixture(r)))
        .filter(|(r, got)| got != &vec![*r])
        .map(|(r, got)| format!("{}: broke {got:?}", r.id()))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
    let ids: std::collections::BTreeSet<_> = Rule::ALL.iter().map(|r| r.id()).collect();
    assert_eq!(ids.len(), Rule::ALL.len(), "two rules share an id");
}

fn faults(body: Vec<Stmt<CTy>>) -> Vec<Rule> {
    let mut f = func(vec![CTy::Int, CTy::Int, CTy::Bool], body, CTy::Unit);
    f.params.push((2, Mode::Read));
    broken(&f, Stage::Raw, &[Callee::default()], 0, &[])
}

fn read_local(l: usize) -> Stmt<CTy> {
    Stmt::Expr(e(EK::Copy(Place::Local(l)), CTy::Int))
}

#[test]
fn initialization_follows_only_the_arms_that_reach_the_read() {
    let init = Stmt::Let(0, e(EK::Int(1), CTy::Int));
    let branch = |other| {
        Stmt::If(
            e(EK::Copy(Place::Local(2)), CTy::Bool),
            vec![init.clone()],
            other,
        )
    };
    assert_eq!(
        faults(vec![branch(vec![read_local(0)])]),
        [Rule::ReadBeforeSet]
    );
    assert_eq!(
        faults(vec![branch(vec![]), read_local(0)]),
        [Rule::ReadBeforeSet]
    );
    assert!(faults(vec![branch(vec![Stmt::Return(None)]), read_local(0)]).is_empty());
    let trap = Stmt::Check {
        kind: CheckKind::Todo,
        cond: e(EK::Bool(false), CTy::Bool),
        msg: String::new(),
        site: 0,
    };
    assert!(faults(vec![branch(vec![trap]), read_local(0)]).is_empty());
    let selected = Stmt::If(e(EK::Bool(false), CTy::Bool), vec![], vec![init.clone()]);
    assert!(faults(vec![selected, read_local(0)]).is_empty());
    let released = vec![init, Stmt::Drop(Place::Local(0))];
    let switch = Stmt::Switch(e(EK::Int(0), CTy::Int), vec![released, vec![]]);
    assert_eq!(
        faults(vec![switch, read_local(0)]),
        [Rule::ReadBeforeSet, Rule::ReadAfterRelease]
    );
}

fn region(lend: bool, body: Vec<Stmt<CTy>>) -> Stmt<CTy> {
    Stmt::Region {
        target: Target::Inst(0),
        args: vec![],
        var: 1,
        lend,
        bound: false,
        body,
        site: 0,
        body_site: 0,
    }
}

#[test]
fn a_lender_runs_once_and_a_generator_may_yield_zero_or_many_items() {
    let init = Stmt::Let(0, e(EK::Int(1), CTy::Int));
    let assign = |lend| region(lend, vec![read_local(1), init.clone()]);
    assert!(faults(vec![assign(true), read_local(0)]).is_empty());
    assert_eq!(
        faults(vec![assign(false), read_local(0)]),
        [Rule::ReadBeforeSet]
    );
    let body = vec![
        read_local(0),
        Stmt::Drop(Place::Local(0)),
        Stmt::Drop(Place::Local(1)),
        Stmt::Continue,
    ];
    assert_eq!(
        faults(vec![init, region(false, body)]),
        [Rule::ReadAfterRelease]
    );
}

#[test]
fn a_lenders_break_and_continue_reach_the_enclosing_loop() {
    let init = Stmt::Let(0, e(EK::Int(1), CTy::Int));
    let looping = |exit| {
        Stmt::Loop(
            vec![region(true, vec![exit]), init.clone()],
            vec![read_local(0)],
            0,
        )
    };
    assert_eq!(
        faults(vec![looping(Stmt::Break), read_local(0)]),
        [Rule::ReadBeforeSet]
    );
    assert_eq!(faults(vec![looping(Stmt::Continue)]), [Rule::ReadBeforeSet]);
}

#[test]
fn a_zero_field_walk_cannot_initialize_an_ordinary_local() {
    let body = vec![
        Stmt::Walk {
            gen: Walks,
            walk: 0,
            of: Ty::Param(0),
            body: vec![Stmt::Let(0, e(EK::Int(1), Ty::Int))],
        },
        Stmt::Return(Some(e(EK::Copy(Place::Local(0)), Ty::Int))),
    ];
    let f = func(vec![Ty::Int], body, Ty::Int);
    assert_eq!(
        broken(&f, Stage::Generic, &[], 0, &[]),
        [Rule::ReadBeforeSet]
    );
}

/// Local 0 is owned, local 1 is lent from it, then `between` runs and local 1 is read.
mod loans;
