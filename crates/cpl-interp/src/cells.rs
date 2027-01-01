//! Lends share a handle. Owned handles share leaf data until the first write.
use crate::{broken, R, V};
use cpl_ir::prog::IntCell;
use std::borrow::Cow;
#[derive(Clone, Debug)]
pub enum Buffer {
    Values(Vec<V>),
    Integers(IntCell, usize, Vec<u64>),
}

impl V {
    pub(super) fn raw(cells: Vec<V>) -> Self {
        Self::buffer(Buffer::Values(cells))
    }
    pub(super) fn packed(cell: IntCell, len: usize, fill: V) -> R<Self> {
        let x = integer(fill)?;
        let buffer = Buffer::Integers(cell, len, cell.filled(len, x));
        Ok(Self::buffer(buffer))
    }
}

impl Buffer {
    pub(super) fn len(&self) -> usize {
        match self {
            Self::Values(xs) => xs.len(),
            Self::Integers(_, len, _) => *len,
        }
    }
    pub(super) fn get(&self, i: usize) -> Cow<'_, V> {
        match self {
            Self::Values(xs) => Cow::Borrowed(&xs[i]),
            Self::Integers(cell, _, words) => Cow::Owned(V::Int(cell.load(words, i))),
        }
    }
    pub(super) fn edit(&mut self, i: usize, f: &mut dyn FnMut(&mut V) -> R<V>) -> R<V> {
        match self {
            Self::Values(xs) => f(&mut xs[i]),
            Self::Integers(cell, _, words) => {
                let mut v = V::Int(cell.load(words, i));
                let result = f(&mut v)?;
                let x = integer(v)?;
                cell.store(words, i, x);
                Ok(result)
            }
        }
    }
}

fn integer(value: V) -> R<i64> {
    if let V::Int(i) = value {
        Ok(i)
    } else if matches!(value, V::Unit) {
        // RawCap and temporarily moved-out cells have no value.
        Ok(0)
    } else {
        broken("non-integer write to integer storage")
    }
}
