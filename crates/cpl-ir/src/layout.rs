//! How a value of each type lies in words. A type's layout is a number; `Layouts` gives its
//! size, its shape and whether it holds storage handles, which copying and dropping count.
use crate::ir::Func;
use crate::prog::{CTy, Program};
use std::collections::BTreeMap;

pub type Lay = u32;

#[derive(Clone, Debug)]
pub enum Shape {
    /// No words: `Unit`.
    Zero,
    /// One word: an integer, a Bool, a Char, a U64, a domain position or a stack address.
    Word,
    /// One word naming a heap object (0: none yet).
    Handle,
    /// Fields at their word offsets.
    Struct(Vec<(u32, Lay)>),
    /// A tag word, then the payload of the member it names.
    Union(Vec<Lay>),
}

#[derive(Default, Clone)]
pub struct Layouts {
    pub shape: Vec<Shape>,
    pub size: Vec<u32>,
    /// The offsets of the handles a value holds, when they are the same for every value (no
    /// union decides them).
    pub flat: Vec<Option<Vec<u32>>>,
    /// The type each layout was made for: what a backend names it by.
    pub ty: Vec<CTy>,
    of: BTreeMap<CTy, Lay>,
}

impl Layouts {
    /// Give another layout table's types local numbers, including aliases that sessions
    /// look up by the declared type rather than its representation.
    pub fn include(&mut self, p: &Program, other: &Self) -> Vec<Lay> {
        let map: Vec<_> = other.ty.iter().map(|t| self.of(p, t)).collect();
        for (t, &l) in &other.of {
            if t != &other.ty[l as usize] {
                self.of.insert(t.clone(), map[l as usize]);
            }
        }
        map
    }

    /// The words the globals take on the stack, below every frame.
    pub fn globals_words(&mut self, p: &Program) -> u64 {
        (p.globals.iter())
            .map(|t| {
                let l = self.of(p, t);
                u64::from(self.size[l as usize])
            })
            .sum()
    }
    /// The words a call of `f` takes on the stack: its return value, then each local, as the
    /// engine lays its frame out.
    pub fn frame_words(&mut self, p: &Program, f: &Func<CTy>) -> u64 {
        let ret = self.of(p, &f.ret);
        let mut n = u64::from(self.size[ret as usize]);
        for t in &f.locals {
            let l = self.of(p, t);
            n += u64::from(self.size[l as usize]);
        }
        n
    }
    /// The words a call of `f` takes against `Limits::stack`: its frame's, and two more, the
    /// return address and frame link a native call keeps. Every backend charges a call this.
    pub fn call_words(&mut self, p: &Program, f: &Func<CTy>) -> u64 {
        self.frame_words(p, f) + 2
    }
    pub fn of(&mut self, p: &Program, t: &CTy) -> Lay {
        if let Some(&l) = self.of.get(t) {
            return l;
        }
        let rep = p.rep(t);
        if rep != t {
            let l = self.of(p, rep);
            self.of.insert(t.clone(), l);
            return l;
        }
        let (shape, size) = match t {
            // A constant argument only names an instance: no value has it as its type.
            CTy::Unit | CTy::Error | CTy::Const(_) => (Shape::Zero, 0),
            CTy::Int
            | CTy::Packed(_)
            | CTy::Range(..)
            | CTy::RangeTo(..)
            | CTy::Bool
            | CTy::Char
            | CTy::U64
            | CTy::F64
            | CTy::Dom(_)
            | CTy::Ref(_) => (Shape::Word, 1),
            // Two words, low then high.
            CTy::I128 => {
                let w = self.of(p, &CTy::Int);
                (Shape::Struct(vec![(0, w), (1, w)]), 2)
            }
            CTy::Raw(_) => (Shape::Handle, 1),
            // A lent value's words are its owner's: the same shape, holding nothing to release.
            CTy::Lent(e) => {
                let l = self.of(p, e) as usize;
                let at = self.push(t, self.shape[l].clone(), self.size[l]);
                self.flat[at as usize] = Some(Vec::new());
                return at;
            }
            CTy::Fn(_, _, ms) => {
                let ls: Vec<Lay> = ms
                    .iter()
                    .map(|k| self.of(p, &CTy::Clo(Box::new(k.clone()))))
                    .collect();
                self.union(ls)
            }
            CTy::Struct(..) if p.sums.contains_key(t) => {
                let ls = p.sums[t].iter().map(|m| self.of(p, m)).collect();
                self.union(ls)
            }
            CTy::Struct(..) => self.fields(p, &p.parts(t)),
            CTy::Clo(k) => self.fields(p, &p.captures(k)),
        };
        let l = self.push(t, shape, size);
        debug_assert!(
            p.stores(t) || self.flat[l as usize].as_deref() == Some(&[]),
            "{t:?} holds a handle that `Program::stores` misses"
        );
        l
    }
    fn push(&mut self, t: &CTy, shape: Shape, size: u32) -> Lay {
        let l = self.shape.len() as Lay;
        let flat = match &shape {
            Shape::Zero | Shape::Word => Some(Vec::new()),
            Shape::Handle => Some(vec![0]),
            Shape::Struct(fs) => fs.iter().try_fold(Vec::new(), |mut v, (at, f)| {
                v.extend(self.flat[*f as usize].as_ref()?.iter().map(|o| at + o));
                Some(v)
            }),
            // A union's handles depend on its member, unless no member holds one.
            Shape::Union(ls) => ls
                .iter()
                .all(|m| self.flat[*m as usize].as_deref() == Some(&[]))
                .then(Vec::new),
        };
        self.flat.push(flat);
        self.shape.push(shape);
        self.size.push(size);
        self.ty.push(t.clone());
        self.of.insert(t.clone(), l);
        l
    }
    fn fields(&mut self, p: &Program, ts: &[CTy]) -> (Shape, u32) {
        let mut at = 0;
        let mut fs = Vec::with_capacity(ts.len());
        for t in ts {
            let l = self.of(p, t);
            fs.push((at, l));
            at += self.size[l as usize];
        }
        (Shape::Struct(fs), at)
    }
    fn union(&mut self, ls: Vec<Lay>) -> (Shape, u32) {
        let size = 1 + ls.iter().map(|l| self.size[*l as usize]).max().unwrap_or(0);
        (Shape::Union(ls), size)
    }
    /// The bytes one storage cell of layout `l` takes against `Limits::memory`: narrow integers
    /// use their proven width, Bool and Char one byte, other values their words.
    pub fn cell_bytes(&self, l: Lay) -> i64 {
        match (&self.shape[l as usize], &self.ty[l as usize]) {
            (Shape::Word, CTy::Packed(cell)) => cell.bytes(),
            (Shape::Word, CTy::Bool | CTy::Char) | (Shape::Zero, _) => 1,
            _ => 8 * i64::from(self.size[l as usize]),
        }
    }
    /// The layout made for `t`, if one was.
    pub fn get(&self, t: &CTy) -> Option<Lay> {
        self.of.get(t).copied()
    }
    /// The word offset and layout of field `i` of a struct, or of member `i`'s payload.
    pub fn part(&self, l: Lay, i: usize) -> Option<(u32, Lay)> {
        match &self.shape[l as usize] {
            Shape::Struct(fs) => fs.get(i).copied(),
            Shape::Union(ls) => ls.get(i).map(|l| (1, *l)),
            _ => None,
        }
    }
    /// The handles a value of layout `l` in `words` holds.
    pub fn handles(&self, l: Lay, words: &[u64], out: &mut Vec<u32>) {
        self.visit_handles(l, words, 0, &mut |at| out.push(words[at] as u32));
    }
    /// Visit owned storage words only. A borrowed field keeps the source's handle.
    pub fn visit_handles(&self, l: Lay, words: &[u64], base: usize, visit: &mut impl FnMut(usize)) {
        if let Some(at) = &self.flat[l as usize] {
            for &offset in at {
                let i = base + offset as usize;
                if words[i] != 0 {
                    visit(i);
                }
            }
            return;
        }
        match &self.shape[l as usize] {
            Shape::Struct(fs) => {
                for &(at, f) in fs {
                    self.visit_handles(f, words, base + at as usize, visit);
                }
            }
            Shape::Union(ls) => {
                if let Some(&m) = ls.get(words[base] as usize) {
                    self.visit_handles(m, words, base + 1, visit);
                }
            }
            Shape::Zero | Shape::Word | Shape::Handle => unreachable!("fixed layouts have offsets"),
        }
    }
}
