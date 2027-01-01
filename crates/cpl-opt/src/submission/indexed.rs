//! Read fields in a buffer cell without materializing the lent record.
//! A direct accessor selects its buffer and index by field paths from two
//! parameters. Compose only forwarding calls with no other work left.
use super::*;

pub(super) struct Access {
    buffer: Place,
    index: Place,
}

impl Access {
    fn at(&self, args: &[Arg<CTy>]) -> Option<Self> {
        let [Arg::View(owner), Arg::Value(key)] = args else {
            return None;
        };
        let EK::Copy(key) = &key.kind else {
            return None;
        };
        if !by_fields(owner) || !by_fields(key) {
            return None;
        }
        let mut buffer = self.buffer.clone();
        let mut index = self.index.clone();
        *buffer.root_mut() = owner.clone();
        *index.root_mut() = key.clone();
        Some(Self { buffer, index })
    }
}

pub(super) fn accessors(
    fs: &[Func<CTy>],
    order: &[usize],
    stack: &Stack,
    p: &Program,
) -> BTreeMap<usize, Access> {
    let mut known = BTreeMap::<usize, Access>::new();
    for &i in order {
        let f = &fs[i];
        let &[(owner, Mode::Read), (key, Mode::Read)] = f.params.as_slice() else {
            continue;
        };
        if f.views != [true, false]
            || !p.plain(&f.locals[key])
            || !matches!(&f.ret, CTy::Lent(t) if matches!(**t, CTy::Struct(..)))
            || f.fast.is_some()
            || f.region.is_some()
            || stack.checked(i)
            || !f.drops.is_empty()
        {
            continue;
        }
        let Some(access) = returned_access(f, &known) else {
            continue;
        };
        if storage::field_base(&access.buffer) == &Place::Local(owner)
            && storage::field_base(&access.index) == &Place::Local(key)
        {
            known.insert(i, access);
        }
    }
    known
}

fn returned_access(f: &Func<CTy>, known: &BTreeMap<usize, Access>) -> Option<Access> {
    let (ret, prefix) = f.body.split_last()?;
    let Stmt::Return(Some(result)) = ret else {
        return None;
    };
    if let EK::Lent(Place::Slot(buffer, index)) = &result.kind {
        return prefix.is_empty().then(|| Access {
            buffer: (**buffer).clone(),
            index: Place::Local(*index),
        });
    }
    let [Stmt::Let(slot, call)] = prefix else {
        return None;
    };
    let EK::Call(Target::Inst(j), args, _) = &call.kind else {
        return None;
    };
    if result.kind != EK::Copy(Place::Local(*slot)) {
        return None;
    }
    known.get(j)?.at(args)
}

// Every mention must be a field read. Stop at the first potential write,
// control transfer or escaping view, even if it doesn't name the record.
fn last_read(rest: &[Stmt<CTy>], slot: usize, uses: usize, readers: &[bool]) -> Option<usize> {
    let mut seen = 1;
    for (i, stmt) in rest.iter().enumerate() {
        let Stmt::Let(_, e) = stmt else { return None };
        let field = |p: &Place| {
            matches!(p, Place::Field(..)) && storage::field_base(p) == &Place::Local(slot)
        };
        let before = seen;
        if operands::read(e, operands::MAX_DEPTH) {
            borrow::any_in(e, &mut |v| {
                if matches!(&v.kind, EK::Copy(p) if field(p)) {
                    seen += 1;
                }
                false
            });
        } else if let EK::Call(Target::Inst(j), args, _) = &e.kind {
            if !readers[*j] || !args.iter().all(|a| matches!(a, Arg::View(_))) {
                return None;
            }
            seen += args
                .iter()
                .filter(|a| matches!(a, Arg::View(p) if field(p)))
                .count();
        } else {
            return None;
        }
        if seen == before {
            return None;
        }
        if seen == uses {
            return Some(i);
        }
    }
    None
}

pub(super) fn project(f: &mut Func<CTy>, known: &BTreeMap<usize, Access>, readers: &[bool]) {
    if known.is_empty() || !f.locals.iter().any(|t| matches!(t, CTy::Lent(_))) {
        return;
    }
    let uses = storage::uses(f);
    let mut removed = BTreeSet::new();
    borrow::rewrite_blocks(&mut f.body, &mut |block| {
        for i in 0..block.len() {
            let [Stmt::Let(pointer, call), Stmt::Let(slot, load), rest @ ..] = &mut block[i..]
            else {
                continue;
            };
            let EK::Call(Target::Inst(j), args, _) = &call.kind else {
                continue;
            };
            if uses[*pointer] != 2
                || !matches!(&load.kind, EK::Copy(Place::Through(base)) if **base == Place::Local(*pointer))
            {
                continue;
            }
            let Some(access) = known.get(j).and_then(|a| a.at(args)) else {
                continue;
            };
            let Some(end) = last_read(rest, *slot, uses[*slot], readers) else {
                continue;
            };
            // Freeze the key once at the original call site.
            let index = f.locals.len();
            f.locals.push(CTy::Int);
            *pointer = index;
            call.ty = CTy::Int;
            call.kind = EK::Copy(access.index);
            let cell = Place::Slot(Box::new(access.buffer), index);
            visit_places(&mut rest[..=end], &mut |p| {
                if p.local() == Some(*slot) {
                    *p.root_mut() = cell.clone();
                }
            });
            removed.insert(*slot);
        }
        block.retain(|s| !matches!(s, Stmt::Let(l, _) if removed.contains(l)));
    });
    storage::mark_lent(f, &removed);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::e;

    #[test]
    fn a_reader_must_finish_before_a_possible_write() {
        let field = Place::Field(Box::new(Place::Local(0)), 1);
        let read = Stmt::Let(1, e(EK::Copy(field.clone())));
        let call = Stmt::Let(2, e(EK::Call(Target::Inst(0), vec![Arg::View(field)], 0)));
        let pair = [read.clone(), call.clone()];
        assert_eq!(last_read(&pair, 0, 3, &[true]), Some(1));
        assert_eq!(last_read(&pair, 0, 3, &[false]), None);
        assert_eq!(last_read(&pair, 0, 4, &[true]), None);
        let write = Stmt::Assign(Place::Local(3), e(EK::Bool(true)));
        assert_eq!(last_read(&[read, write, call], 0, 3, &[true]), None);
    }
}
