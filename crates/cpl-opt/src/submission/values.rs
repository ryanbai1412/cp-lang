//! Straight-line facts used only to decide submission branches. Evaluating
//! a condition must be effect-free. Observing a binding keeps its evaluation.
use super::*;

/// A tag says nothing about the payload. Keep it distinct from the integer
/// obtained by reading it, so only a Tag operation can use it as a number.
#[derive(Clone, Copy)]
pub(super) enum Known {
    Scalar(Scalar),
    Tag(usize),
}

fn literal(e: &Expr<CTy>) -> Option<Known> {
    if let EK::MakeUnion(tag, value) = &e.kind {
        if matches!(&value.kind, EK::MakeStruct(fields) if fields.is_empty()) {
            return Some(Known::Tag(*tag));
        }
    }
    if let EK::Bool(b) = e.kind {
        return Some(Known::Scalar(Scalar::Bool(b)));
    }
    if let EK::Int(i) = e.kind {
        return Some(Known::Scalar(Scalar::Int(i)));
    }
    None
}

/// Only the result is known. A call with arguments must still evaluate them.
pub(super) fn constant(f: &Func<CTy>) -> Option<Known> {
    let [Stmt::Return(Some(e))] = &f.body[..] else {
        return None;
    };
    if f.fast.is_some() || f.region.is_some() || !f.drops.is_empty() {
        return None;
    }
    literal(e)
}

/// Link puts immutable library constants first in main. Only use the
/// literal prefix: a later initializer could call code that reads a
/// global before its initialization. A localized slot needs no entry.
pub(super) fn globals(
    fs: &[Func<CTy>],
    entry: &[Stmt<CTy>],
    slots: &BTreeMap<cpl_base::ids::ItemNo, usize>,
    constants: &[Option<Known>],
) -> BTreeMap<usize, Scalar> {
    let mut values = BTreeMap::new();
    for stmt in entry {
        let Stmt::Assign(
            dest,
            Expr {
                kind: EK::Call(Target::Inst(i), args, _),
                ..
            },
        ) = stmt
        else {
            break;
        };
        let FuncKey::Const(item) = fs[*i].key else {
            break;
        };
        if !args.is_empty() {
            break;
        }
        let Some(Known::Scalar(value)) = constants[*i] else {
            break;
        };
        if let Place::Local(_) = dest {
            continue;
        }
        let Place::Global(g) = dest else { break };
        if slots.get(&item) != Some(g) {
            break;
        }
        values.insert(*g, value);
    }
    values
}

/// Facts for a straight-line run of scalar bindings. Stop at any unknown
/// operation (including calls, lends and control flow), so no fact crosses a
/// possible mutation. Only track locals defined here, never reference params.
#[derive(Default)]
pub(super) struct Scalars(BTreeMap<usize, Known>);

impl Scalars {
    pub(super) fn defined(&self, local: usize) -> bool {
        self.0.contains_key(&local)
    }

    pub(super) fn eval(&self, e: &Expr<CTy>, facts: &Conditions) -> Option<Scalar> {
        if !matches!(e.ty, CTy::Int | CTy::Bool) {
            return None;
        }
        if let Some(Known::Scalar(v)) = literal(e) {
            return Some(v);
        }
        if let EK::Copy(Place::Global(g)) = e.kind {
            return facts.globals.get(&g).copied();
        }
        if let EK::Tag(Place::Local(l)) = e.kind {
            let Known::Tag(tag) = *self.0.get(&l)? else {
                return None;
            };
            return Some(Scalar::Int(i64::try_from(tag).ok()?));
        }
        if let EK::Copy(p) = &e.kind {
            if let Some((_, value)) = facts.fixed.iter().find(|(place, _)| place == p) {
                return Some(Scalar::Bool(*value));
            }
        }
        if let EK::Copy(Place::Local(l)) = e.kind {
            let Known::Scalar(v) = *self.0.get(&l)? else {
                return None;
            };
            return Some(v);
        }
        let EK::Intr(op, args, site) = &e.kind else {
            return None;
        };
        if !ops::on_scalars(*op) || facts.origins[*site as usize] != 0 {
            return None;
        }
        let arg = |a: &Arg<CTy>| {
            let Arg::Value(x) = a else { return None };
            self.eval(x, facts)
        };
        match &args[..] {
            [x] => ops::scalar(*op, &[arg(x)?])?.ok(),
            [x, y] => ops::scalar(*op, &[arg(x)?, arg(y)?])?.ok(),
            [] | [_, _, _, ..] => None,
        }
    }

    pub(super) fn observe(&mut self, stmt: &Stmt<CTy>, facts: &Conditions) {
        if let Stmt::Let(l, e) | Stmt::Assign(Place::Local(l), e) = stmt {
            if matches!(stmt, Stmt::Let(..)) || self.0.contains_key(l) {
                let value = if let EK::Call(Target::Inst(i), ..) = e.kind {
                    // Arguments can mutate any previously tracked local.
                    self.0.clear();
                    facts.constants[i]
                } else if let EK::Copy(Place::Local(src)) = e.kind {
                    self.0.get(&src).copied()
                } else if matches!(e.kind, EK::MakeUnion(..)) {
                    literal(e)
                } else {
                    self.eval(e, facts).map(Known::Scalar)
                };
                if let Some(v) = value {
                    self.0.insert(*l, v);
                    return;
                }
            }
        }
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{e, func};
    use cpl_base::ids::ItemNo;

    #[test]
    fn global_facts_require_the_linked_slot_and_an_uninterrupted_literal_prefix() {
        let mut literal = func(vec![Stmt::Return(Some(e(EK::Bool(true))))]);
        literal.key = FuncKey::Const(ItemNo(1));
        let mut computed = func(vec![Stmt::Return(Some(e(EK::Copy(Place::Global(4)))))]);
        computed.key = FuncKey::Const(ItemNo(2));
        let fs = [literal, computed];
        let slots = BTreeMap::from([(ItemNo(1), 4), (ItemNo(2), 5)]);
        let constants = fs.each_ref().map(constant);
        let init = |g, i| Stmt::Assign(Place::Global(g), e(EK::Call(Target::Inst(i), vec![], 0)));
        let facts = |entry: &[_]| globals(&fs, entry, &slots, &constants);
        assert_eq!(
            facts(&[init(4, 0), init(5, 1)]),
            BTreeMap::from([(4, Scalar::Bool(true))])
        );
        assert!(facts(&[init(5, 1), init(4, 0)]).is_empty());
        assert!(facts(&[init(0, 0)]).is_empty());
        assert!(globals(&fs, &[init(4, 0)], &slots, &[None, None]).is_empty());
    }
}
