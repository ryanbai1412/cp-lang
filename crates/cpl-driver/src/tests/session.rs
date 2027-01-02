//! Sessions on both backends (contract 7): a call on a run's globals, data in and out, a
//! cancel that stops a call, and a checkpoint that takes calls back.
use super::*;
use cpl_ir::run::{RunInput, Value};
use cpl_ir::session::{Backend, Called, Ran, Session};

const SRC: &str = "var g = 1\n\
fn bump(k: Int) -> Int:\n    g = g + k\n    g\n\
fn made(n: Int) -> List<Int> = [k * k for k in 0..n]\n\
fn total(xs: List<Int>) -> Int:\n    var t = 0\n    for x in xs:\n        t = t + x\n    t\n\
fn spin() -> Int:\n    var t = 0\n    while true:\n        t = t + 1\n    t\n\
print(bump(1))\n";

fn compiled() -> Compiled {
    compile(SRC, &Roots::std(), false, None, Checks::CHECKED).expect("compiles")
}

/// Each backend's session of `c`, run to its end.
fn each(c: &Compiled, mut go: impl FnMut(&str, &mut dyn Session)) {
    let (p, fs) = c.form(Form::Raw);
    let interp = cpl_interp::Interp::new(p, fs);
    let engine = c.engine();
    let backends: [(&str, &dyn Backend); 2] = [("interp", &interp), ("engine", &engine)];
    for (name, b) in backends {
        let mut s = b.start(RunInput::fixed(""));
        assert_eq!(s.run(), Ran::Ended, "{name}");
        go(name, &mut *s);
    }
}

fn fn_named(c: &Compiled, name: &str) -> usize {
    let fs = c.form(Form::Raw).1;
    fs.iter()
        .position(|f| f.name == name)
        .unwrap_or_else(|| panic!("no fn {name}"))
}

fn int(v: i64) -> Value {
    Value {
        words: vec![v as u64],
        storages: Vec::new(),
    }
}

#[test]
fn a_call_runs_on_the_globals_the_run_left() {
    let c = compiled();
    let bump = fn_named(&c, "bump");
    each(&c, |name, s| {
        assert_eq!(
            s.call(bump, &[int(5)]).map_err(|e| format!("{e:?}")),
            Ok(int(7)),
            "{name}"
        );
        assert_eq!(
            s.call(bump, &[int(1)]).map_err(|e| format!("{e:?}")),
            Ok(int(8)),
            "{name}"
        );
    });
}

#[test]
fn a_list_goes_out_and_comes_back_as_data() {
    let c = compiled();
    let (made, total) = (fn_named(&c, "made"), fn_named(&c, "total"));
    let mut lists = Vec::new();
    each(&c, |name, s| {
        let xs = s
            .call(made, &[int(4)])
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let t = s.call(total, std::slice::from_ref(&xs));
        assert_eq!(t.map_err(|e| format!("{e:?}")), Ok(int(14)), "{name}");
        lists.push(xs);
    });
    assert_eq!(
        lists[0], lists[1],
        "a list is the same data from either backend"
    );
}

#[test]
fn a_cancel_stops_a_call_and_the_run_goes_on() {
    let c = compiled();
    let (spin, bump) = (fn_named(&c, "spin"), fn_named(&c, "bump"));
    each(&c, |name, s| {
        s.cancel().cancel();
        assert!(
            matches!(s.call(spin, &[]), Err(Called::Cancelled)),
            "{name}"
        );
        let after = s.call(bump, &[int(2)]).map_err(|e| format!("{e:?}"));
        assert_eq!(after, Ok(int(4)), "{name}");
    });
}

#[test]
fn a_checkpoint_takes_back_the_calls_after_it() {
    let c = compiled();
    let bump = fn_named(&c, "bump");
    each(&c, |name, s| {
        let cp = s.snapshot();
        assert!(s.call(bump, &[int(5)]).is_ok(), "{name}");
        assert_eq!(s.restore(&cp), Ok(()), "{name}");
        assert_eq!(
            s.call(bump, &[int(1)]).map_err(|e| format!("{e:?}")),
            Ok(int(3)),
            "{name}"
        );
    });
}

#[test]
fn a_call_refuses_what_is_not_data_or_does_not_fit() {
    let c = compiled();
    let (bump, total) = (fn_named(&c, "bump"), fn_named(&c, "total"));
    each(&c, |name, s| {
        assert!(
            matches!(s.call(bump, &[]), Err(Called::Refused(_))),
            "{name}"
        );
        assert!(
            matches!(s.call(usize::MAX, &[]), Err(Called::Refused(_))),
            "{name}"
        );
        assert!(
            matches!(s.call(total, &[int(0)]), Err(Called::Refused(_))),
            "{name}"
        );
    });
}

#[test]
fn repeated_runs_share_code_and_start_with_fresh_globals() {
    let mut c = compiled();
    assert!(c.prepared.get().is_none());
    assert_eq!(c.run("").output, "2\n");
    let prepared = c.prepared.get().unwrap();
    let result = c.sliced(
        Vec::new(),
        Box::new(std::io::sink()),
        8,
        Default::default(),
        &mut |_| u64::MAX,
    );
    assert_eq!(result.stop, crate::runs::Stop::Ended);
    assert!(result.outcome.trap.is_none());
    assert_eq!(c.run("").output, "2\n");
    assert!(std::ptr::eq(prepared, c.prepared.get().unwrap()));
    c.without_fast();
    assert!(c.prepared.get().is_none());
    assert_eq!(c.run("").output, "2\n");
}
