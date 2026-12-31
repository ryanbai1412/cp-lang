use super::*;
use cpl_ir::ops;
use cpl_ty::intr::Intr;

fn not(d: Reg, a: Reg) -> Op {
    let sig = ops::sig(Intr::Not, ops::Operand::Bool);
    Op::Row {
        op: Intr::Not,
        k: ops::Kernel::Unary(sig),
        d,
        a,
        b: 0,
    }
}

/// A loop head as statements compile it: `if !c goto 3; goto 4; goto 6; body; goto 0`.
#[test]
fn a_loop_head_becomes_one_conditional_jump() {
    let mut ops = vec![
        Op::JumpUnless { c: 1, t: 2 },
        Op::Jump { t: 3 },
        Op::Jump { t: 5 },
        Op::Imm { d: 2, v: 7 },
        Op::Jump { t: 0 },
        Op::Leave(crate::compile::Leave::Return),
    ];
    let mut marks = vec![(0, 0), (3, 1)];
    loop {
        thread(&mut ops, &mut []);
        let keep = kept(&ops, &[]);
        if keep.iter().all(|&k| k) {
            break;
        }
        renumber(&mut ops, &mut marks, &mut [], &keep, &mut Vec::new());
    }
    let shown: Vec<String> = ops.iter().map(|o| format!("{o:?}")).collect();
    assert_eq!(
        shown,
        [
            "JumpUnless { c: 1, t: 3 }",
            "Imm { d: 2, v: 7 }",
            "Jump { t: 0 }",
            "Leave(Return)"
        ]
    );
    assert_eq!(marks, [(0, 0), (1, 1)]);
}

/// A move's readers read its source, a place indexed by it becomes one indexed by the
/// source, and then the move goes. Leaving a region body may read any register, so there
/// nothing goes; nor does anything in a register whose address is taken.
#[test]
fn a_register_nothing_reads_again_is_not_set() {
    let ops = vec![
        Op::Imm { d: 1, v: 5 },
        Op::Move { d: 2, s: 1, n: 1 },
        not(3, 2),
        Op::Move { d: 4, s: 3, n: 1 },
        Op::Peek { d: 6, p: 0 },
        Op::JumpIf { c: 6, t: 7 },
        Op::Imm { d: 7, v: 1 },
        Op::Leave(crate::compile::Leave::Return),
    ];
    let places = vec![PlaceCode {
        root: Root::Local(5),
        steps: vec![Step::Slot { i: 4, stride: 1 }],
    }];
    let lays = Layouts::default();
    let run = |pinned: &dyn Fn(Reg) -> bool, leaving| {
        let (mut ops, mut places) = (ops.clone(), places.clone());
        forward(&mut ops, &mut places, &lays, &[], pinned);
        let keep = unread(&ops, &places, &lays, &[], pinned, leaving);
        (
            format!("{:?} {:?}", ops[2], places.last().unwrap().steps),
            keep,
        )
    };
    let (not, keep) = run(&|_| false, Some(&[(0, 1)]));
    assert_eq!(
        not,
        format!("{:?} [Slot {{ i: 3, stride: 1 }}]", self::not(3, 1))
    );
    assert_eq!(keep, [true, false, true, false, true, true, false, true]);
    let (_, keep) = run(&|_| false, None);
    assert!(keep.iter().all(|&k| k));
    let (not, keep) = run(&|_| true, Some(&[(0, 1)]));
    assert_eq!(
        not,
        format!("{:?} [Slot {{ i: 4, stride: 1 }}]", self::not(3, 2))
    );
    assert!(keep.iter().all(|&k| k));
}

/// A place traps only where it indexes a cell, so storing to a global needs no origin.
#[test]
fn only_an_index_traps_in_a_place() {
    let places = [
        PlaceCode {
            root: Root::Global(0),
            steps: vec![Step::Off(1)],
        },
        PlaceCode {
            root: Root::Local(0),
            steps: vec![Step::Slot { i: 1, stride: 1 }],
        },
    ];
    assert!(!traps(&Op::Put { p: 0, s: 2, n: 1 }, &places));
    assert!(traps(&Op::Put { p: 1, s: 2, n: 1 }, &places));
    assert!(traps(&Op::Peek { d: 2, p: 1 }, &places));
}

/// Releasing or retaining a value runs no code that can trap, so a block whose ways leave
/// different origins before its frame's releases still reads its origins from a table.
#[test]
fn a_release_needs_no_line() {
    assert!(!traps(&Op::Drop { s: 1, lay: 0 }, &[]));
    assert!(!traps(&Op::Retain { s: 1, lay: 0 }, &[]));
}

/// `t = x; t[i] = v; x = t` writes `x[i]` and then copies `x` to `t`, which nothing reads,
/// so both copies go, also when a path sets `t` again. A jump past the copy back keeps both.
#[test]
fn a_copy_out_and_back_works_on_the_original() {
    let places = vec![PlaceCode {
        root: Root::Local(5),
        steps: vec![Step::Slot { i: 4, stride: 1 }],
    }];
    let lays = Layouts::default();
    let run = |ops: Vec<Op>| {
        let (mut ops, mut places) = (ops, places.clone());
        forward(&mut ops, &mut places, &lays, &[], &|_| false);
        let keep = unread(&ops, &places, &lays, &[], &|_| false, Some(&[(0, 1)]));
        let kept: Vec<String> = (ops.iter().zip(&keep))
            .filter(|(_, &k)| k)
            .map(|(op, _)| match place_of(&mut op.clone()) {
                Some(&mut p) => format!("{op:?} {:?}", places[p as usize].root),
                None => format!("{op:?}"),
            })
            .collect();
        kept
    };
    let put = Op::Put { p: 0, s: 3, n: 1 };
    let back = Op::Move { d: 2, s: 5, n: 1 };
    let leave = Op::Leave(crate::compile::Leave::Return);
    let kept = run(vec![Op::Move { d: 5, s: 2, n: 1 }, put, back, leave]);
    assert_eq!(kept, ["Put { p: 1, s: 3, n: 1 } Local(2)", "Leave(Return)"]);
    let jump = Op::JumpIf { c: 3, t: 4 };
    let kept = run(vec![Op::Move { d: 5, s: 2, n: 1 }, jump, put, back, leave]);
    assert_eq!(kept[2], "Put { p: 0, s: 3, n: 1 } Local(5)");
    let jump = Op::JumpIf { c: 3, t: 3 };
    let set = Op::Move { d: 5, s: 6, n: 1 };
    let kept = run(vec![
        Op::Move { d: 5, s: 2, n: 1 },
        jump,
        set,
        put,
        back,
        leave,
    ]);
    assert_eq!(
        kept,
        [
            "JumpIf { c: 3, t: 3 }",
            "Move { d: 2, s: 6, n: 1 }",
            "Put { p: 1, s: 3, n: 1 } Local(2)",
            "Leave(Return)"
        ]
    );
}

/// A move's readers past a join read its source when every jump into the join comes from
/// after the move; a join a later jump also reaches keeps reading the move.
#[test]
fn a_move_reaches_past_a_join_only_its_own_jumps_reach() {
    let ops = |back: bool| {
        vec![
            Op::Move { d: 2, s: 1, n: 1 },
            Op::JumpUnless { c: 5, t: 3 },
            Op::Imm { d: 6, v: 1 },
            not(3, 2),
            Op::JumpIf { c: 5, t: 6 },
            Op::Imm { d: 7, v: 0 },
            not(4, 2),
            if back {
                Op::Jump { t: 6 }
            } else {
                Op::Imm { d: 8, v: 0 }
            },
            Op::Leave(crate::compile::Leave::Return),
        ]
    };
    let lays = Layouts::default();
    let run = |back| {
        let mut ops = ops(back);
        forward(&mut ops, &mut Vec::new(), &lays, &[], &|_| false);
        format!("{:?} {:?}", ops[3], ops[6])
    };
    assert_eq!(run(false), format!("{:?} {:?}", not(3, 1), not(4, 1)));
    assert_eq!(run(true), format!("{:?} {:?}", not(3, 1), not(4, 2)));
}

/// A drop of a register still zero on every way in becomes a zero, and both go when
/// nothing reads the register; a drop after the register is set again stays.
#[test]
fn a_release_of_a_register_still_zero_goes() {
    let mut ops = vec![
        Op::Zero { d: 1, n: 1 },
        Op::JumpUnless { c: 5, t: 3 },
        Op::Imm { d: 6, v: 1 },
        Op::Drop { s: 1, lay: 0 },
        Op::Imm { d: 1, v: 9 },
        Op::Drop { s: 1, lay: 0 },
        Op::Leave(crate::compile::Leave::Return),
    ];
    let mut lays = Layouts::default();
    lays.size.push(1);
    lays.flat.push(Some(vec![0]));
    forward(&mut ops, &mut Vec::new(), &lays, &[], &|_| false);
    assert_eq!(
        format!("{:?} {:?}", ops[3], ops[5]),
        "Zero { d: 1, n: 1 } Drop { s: 1, lay: 0 }"
    );
    let keep = unread(&ops, &[], &lays, &[], &|_| false, Some(&[(0, 1)]));
    assert!(!keep[0] && !keep[3] && keep[5]);
}

/// A store through a place rooted in a register still zero sets it, so its drop stays.
#[test]
fn unzero_stops_at_a_store_through_the_zeroed_register() {
    let mut ops = vec![
        Op::Zero { d: 1, n: 1 },
        Op::Put { p: 0, s: 2, n: 1 },
        Op::Drop { s: 1, lay: 0 },
        Op::Leave(crate::compile::Leave::Return),
    ];
    let mut places = vec![PlaceCode {
        root: Root::Local(1),
        steps: vec![],
    }];
    let mut lays = Layouts::default();
    lays.size.push(1);
    lays.flat.push(Some(vec![0]));
    forward(&mut ops, &mut places, &lays, &[], &|_| false);
    assert_eq!(format!("{:?}", ops[2]), "Drop { s: 1, lay: 0 }");
}

/// Leaving a fn reads its result, its lent parameters and the locals it drops, not
/// every local: a local's last write that nothing else reads goes.
#[test]
fn leaving_a_fn_reads_only_what_its_caller_sees() {
    let ops = [
        Op::Imm { d: 3, v: 1 },
        Op::Imm { d: 0, v: 2 },
        Op::Leave(crate::compile::Leave::Return),
    ];
    let lays = Layouts::default();
    let kept = |leaving: &[Words]| unread(&ops, &[], &lays, &[], &|_| false, Some(leaving));
    assert_eq!(kept(&[(0, 1)]), [false, true, true]);
    assert_eq!(kept(&[(0, 1), (3, 1)]), [true, true, true]);
}

/// A comparison and the jump on it become one op, which still sets the result; a jump
/// something lands on stays its own op, and so does a jump on another register.
#[test]
fn a_comparison_and_its_jump_become_one_op() {
    let lt = |d| Op::Row {
        op: Intr::Lt,
        k: ops::Kernel::Cmp(ops::Operand::Int),
        d,
        a: 1,
        b: 2,
    };
    let mut ops = vec![
        lt(0),
        Op::JumpUnless { c: 0, t: 6 },
        lt(0),
        Op::JumpIf { c: 3, t: 6 },
        lt(0),
        Op::JumpIf { c: 0, t: 0 },
    ];
    let tables = vec![vec![5]];
    ops.push(Op::Switch { c: 0, table: 0 });
    let keep = fusable(&mut ops, &tables);
    assert_eq!(keep, [true, false, true, true, true, true, true]);
    assert!(matches!(
        ops[0],
        Op::CmpJump {
            d: 0,
            t: 6,
            when: false,
            ..
        }
    ));
    assert!(matches!(ops[2], Op::Row { .. }));
    assert!(matches!(ops[4], Op::Row { .. }));
}

/// A row traps only where its op can fault: a wrapping add never does, so a loop's step
/// leaves its block's origins a table; a checked add can overflow.
#[test]
fn only_a_row_that_can_fault_traps() {
    let row = |op| Op::Row {
        op,
        k: ops::Kernel::Int,
        d: 0,
        a: 1,
        b: 2,
    };
    assert!(!traps(&row(Intr::AddWrap), &[]));
    assert!(traps(&row(Intr::Add), &[]));
}

/// A kept origin around moves goes; around a `Take`, which can trap, it stays.
#[test]
fn a_line_nothing_can_trap_at_is_not_kept() {
    let ops = vec![
        Op::Enter { origin: 3, save: 9 },
        Op::Drop { s: 1, lay: 0 },
        Op::Enter { origin: 0, save: 8 },
        Op::Move { d: 1, s: 2, n: 1 },
        Op::Restore { save: 8 },
        Op::Take { d: 1, p: 0, n: 1 },
        Op::Restore { save: 9 },
        Op::Enter { origin: 0, save: 7 },
        Op::Move { d: 1, s: 2, n: 1 },
        Op::Restore { save: 7 },
    ];
    let keep = quiet(&ops, &[], &[]);
    assert_eq!(
        keep,
        [true, true, false, true, false, true, true, false, true, false]
    );
}

/// Around a `Take`, which can trap, a pair entering no origin goes, and so does one entering
/// the origin already set; one entering another origin stays, as does one whose set origin is
/// reached by a jump that may set another. A jump inside a pair keeps it from going only
/// when it comes from outside. A pair whose save a call stack reads stays.
#[test]
fn a_line_already_set_is_not_entered_again() {
    let ops = vec![
        Op::Enter { origin: 0, save: 9 },
        Op::Take { d: 1, p: 0, n: 1 },
        Op::Restore { save: 9 },
        Op::At { origin: 5 },
        Op::Enter { origin: 5, save: 9 },
        Op::Take { d: 1, p: 0, n: 1 },
        Op::Restore { save: 9 },
        Op::Enter { origin: 4, save: 9 },
        Op::Take { d: 1, p: 0, n: 1 },
        Op::Restore { save: 9 },
        Op::Imm { d: 1, v: 0 },
        Op::Enter { origin: 4, save: 9 },
        Op::Take { d: 1, p: 0, n: 1 },
        Op::Restore { save: 9 },
        Op::JumpIf { c: 1, t: 10 },
        Op::Enter { origin: 0, save: 9 },
        Op::JumpIf { c: 1, t: 18 },
        Op::Take { d: 1, p: 0, n: 1 },
        Op::Restore { save: 9 },
        Op::Enter { origin: 0, save: 9 },
        Op::Take { d: 1, p: 0, n: 1 },
        Op::Restore { save: 9 },
        Op::JumpIf { c: 1, t: 21 },
    ];
    let keep = quiet(&ops, &[], &[]);
    let kept: Vec<usize> = (0..ops.len()).filter(|&i| keep[i]).collect();
    let chained = quiet(&ops, &[], &[9]);
    assert_eq!(chained.iter().filter(|&&k| k).count(), ops.len());
    assert_eq!(
        kept,
        [1, 3, 5, 7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 20, 21, 22]
    );
}
