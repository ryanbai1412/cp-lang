//! A heap location counts logical words, including for narrow integer storage.
use super::{Arc, Lay, Loc, Obj, M};
use cpl_ir::prog::{CTy, IntCell};

impl Obj {
    pub(super) fn word(&self, i: usize) -> u64 {
        match self.packed {
            Some(cell) => cell.load(&self.words, i) as u64,
            None => self.words[i],
        }
    }

    fn set_word(&mut self, i: usize, value: u64) {
        let words = Arc::make_mut(&mut self.words);
        match self.packed {
            Some(cell) => cell.store(words, i, value as i64),
            None => words[i] = value,
        }
    }

    pub(super) fn clear(&mut self, at: usize, size: usize) {
        if size == 1 {
            self.set_word(at, 0);
        } else {
            Arc::make_mut(&mut self.words)[at..at + size].fill(0);
        }
    }
}

impl M<'_> {
    pub(super) fn packing(&self, elem: Lay) -> Option<IntCell> {
        if let CTy::Packed(cell) = self.c.lays.ty[elem as usize] {
            Some(cell)
        } else {
            None
        }
    }

    pub(super) fn empty_words(&self, elem: Lay, len: usize) -> Vec<u64> {
        match self.packing(elem) {
            Some(cell) => cell.filled(len, 0),
            None => vec![0; len * self.size(elem)],
        }
    }

    pub(super) fn word(&self, loc: Loc) -> u64 {
        match loc.h {
            0 => self.stack[loc.i],
            h => self.heap[h as usize].word(loc.i),
        }
    }
    pub(super) fn set_word(&mut self, loc: Loc, v: u64) {
        match loc.h {
            0 => self.stack[loc.i] = v,
            h => self.heap[h as usize].set_word(loc.i, v),
        }
    }
    /// Copies `n` stack words at `s` to `d`.
    pub(super) fn copy(&mut self, s: usize, d: usize, n: usize) {
        if n == 1 {
            self.stack[d] = self.stack[s];
        } else {
            self.stack.copy_within(s..s + n, d);
        }
    }
    /// Copies `n` words at `loc` to stack address `a`.
    pub(super) fn read(&mut self, loc: Loc, a: usize, n: usize) {
        match loc.h {
            0 => self.copy(loc.i, a, n),
            h if n == 1 => self.stack[a] = self.heap[h as usize].word(loc.i),
            h => {
                self.stack[a..a + n].copy_from_slice(&self.heap[h as usize].words[loc.i..loc.i + n])
            }
        }
    }
    /// Copies `n` words at stack address `a` to `loc`.
    pub(super) fn write(&mut self, loc: Loc, a: usize, n: usize) {
        match loc.h {
            0 => self.copy(a, loc.i, n),
            h if n == 1 => self.heap[h as usize].set_word(loc.i, self.stack[a]),
            h => Arc::make_mut(&mut self.heap[h as usize].words)[loc.i..loc.i + n]
                .copy_from_slice(&self.stack[a..a + n]),
        }
    }
}
