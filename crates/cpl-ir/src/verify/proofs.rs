use super::{CTy, CheckKind, Func, Proved, Rule, Site, Stmt, Walk};

/// Proof accounting runs after every pass. Collect just the checks, without
/// verifying availability and loan lifetimes again on both bodies.
fn checks(f: &Func<CTy>) -> Vec<(CheckKind, Site)> {
    struct Checks(Vec<(CheckKind, Site)>);
    impl<'f> Walk<'f, CTy> for Checks {
        fn statement(&mut self, s: &'f Stmt<CTy>) {
            if let Stmt::Check { kind, site, .. } = s {
                self.0.push((*kind, *site));
            }
        }
    }
    let mut found = Checks(Vec::new());
    found.block(&f.body);
    found.0
}

/// What instance `func` breaks of the optimized contract against its canonical IR: each check
/// the optional passes left out needs its own `Proved` (contract 6, proof-accounted).
pub fn accounted(
    func: usize,
    canon: &Func<CTy>,
    opt: &Func<CTy>,
    proved: &[Proved],
) -> Vec<String> {
    let mut left = checks(opt);
    // Each surviving check or proof covers one occurrence, even at a shared site.
    left.extend(
        proved
            .iter()
            .filter(|p| p.func == func)
            .map(|p| (p.kind, p.site)),
    );
    let mut out = Vec::new();
    for c in checks(canon) {
        match left.iter().position(|x| *x == c) {
            Some(i) => {
                left.swap_remove(i);
            }
            None => out.push(format!(
                "{}: its {:?} check at site {} left out with no fact proving it [{}]",
                opt.shown,
                c.0,
                c.1,
                Rule::UnprovedCheck.id()
            )),
        }
    }
    out
}
