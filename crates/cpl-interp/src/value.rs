//! Values crossing a run's edge (`run::Value`): the words `Layouts` lays a type out in, read
//! into the interpreter's values and back, by type.
use crate::V;
use cpl_ir::layout::{Layouts, Shape};
use cpl_ir::ops::{self, Operand};
use cpl_ir::prog::{CTy, Program};
use cpl_ir::run::{Storage, Value};
use cpl_ir::session::data;
use std::rc::Rc;

type Got<T> = Result<T, &'static str>;
pub(crate) const NOT_DATA: &str = "a value that is not data: a reference, fn, view or range";

/// The words and storages of a value of type `t` crossing the edge.
pub(crate) struct Edge<'a> {
    pub p: &'a Program,
    pub lays: &'a mut Layouts,
}

impl Edge<'_> {
    /// `v` as a value of type `t`.
    pub(crate) fn taken_in(&mut self, t: &CTy, v: &Value) -> Got<V> {
        let l = self.lays.of(self.p, t);
        if v.words.len() != self.lays.size[l as usize] as usize {
            return Err("an argument of another size than its param");
        }
        self.read(t, &v.words, v, 0)
    }
    fn read(&mut self, t: &CTy, words: &[u64], v: &Value, depth: usize) -> Got<V> {
        let p = self.p;
        let t = p.rep(t);
        if !data(t) {
            return Err(NOT_DATA);
        }
        if depth > v.storages.len() {
            return Err("a storage that holds itself");
        }
        let l = self.lays.of(p, t);
        Ok(match (t, self.lays.shape[l as usize].clone()) {
            (_, Shape::Zero) => V::Unit,
            (CTy::Dom(_), _) => V::Int(words[0] as i64),
            (_, Shape::Handle) => {
                let CTy::Raw(elem) = t else {
                    return Err("a handle of a type that is not storage");
                };
                let i = (words[0] as usize).checked_sub(1);
                let s =
                    (i.and_then(|i| v.storages.get(i))).ok_or("a storage handle naming none")?;
                let el = self.lays.of(p, elem);
                let stride = self.lays.size[el as usize] as usize;
                if s.cells.len() as u64 != s.len * stride as u64 {
                    return Err("a storage whose cells are not its length");
                }
                let cells = (0..s.len as usize)
                    .map(|k| self.read(elem, &s.cells[k * stride..], v, depth + 1))
                    .collect::<Got<Vec<V>>>()?;
                V::Raw(Rc::new(cells))
            }
            (_, Shape::Union(ls)) => {
                let tag = words[0] as usize;
                let members = &p.sums[t];
                let m = members
                    .get(tag)
                    .filter(|_| tag < ls.len())
                    .ok_or("a tag no member has")?;
                V::Union(tag as u32, Box::new(self.read(m, &words[1..], v, depth)?))
            }
            (_, Shape::Struct(fs)) if !matches!(t, CTy::I128) => {
                let parts = p.parts(t);
                let fields = (parts.iter().zip(&fs))
                    .map(|(f, &(at, _))| self.read(f, &words[at as usize..], v, depth))
                    .collect::<Got<Vec<V>>>()?;
                V::Agg(Rc::new(fields))
            }
            (_, Shape::Struct(_) | Shape::Word) => {
                let k = Operand::of(t);
                let w = [words[0], words.get(1).copied().unwrap_or(0)];
                crate::value(ops::load(k, w).ok_or(NOT_DATA)?)
            }
        })
    }
    /// `v`, a value of type `t`, as words and storages: each storage its own.
    pub(crate) fn out_of(&mut self, t: &CTy, v: &V) -> Got<Value> {
        let l = self.lays.of(self.p, t);
        let mut out = Value {
            words: vec![0; self.lays.size[l as usize] as usize],
            storages: Vec::new(),
        };
        let mut words = std::mem::take(&mut out.words);
        self.write(t, v, &mut words, &mut out.storages)?;
        out.words = words;
        Ok(out)
    }
    fn write(&mut self, t: &CTy, v: &V, words: &mut [u64], out: &mut Vec<Storage>) -> Got<()> {
        let p = self.p;
        let t = p.rep(t);
        if !data(t) {
            return Err(NOT_DATA);
        }
        let l = self.lays.of(p, t);
        match (self.lays.shape[l as usize].clone(), v) {
            (Shape::Zero, _) => {}
            (Shape::Handle, V::Raw(cells)) => {
                let CTy::Raw(elem) = t else {
                    return Err("a handle of a type that is not storage");
                };
                let el = self.lays.of(p, elem);
                let stride = self.lays.size[el as usize] as usize;
                out.push(Storage {
                    len: cells.len() as u64,
                    cells: Vec::new(),
                });
                let i = out.len();
                let mut ws = vec![0; cells.len() * stride];
                for (k, c) in cells.iter().enumerate() {
                    self.write(elem, c, &mut ws[k * stride..], out)?;
                }
                out[i - 1].cells = ws;
                words[0] = i as u64;
            }
            (Shape::Union(_), V::Union(tag, x)) => {
                let m = p.sums[t]
                    .get(*tag as usize)
                    .ok_or("a tag no member has")?
                    .clone();
                words[0] = *tag as u64;
                self.write(&m, x, &mut words[1..], out)?;
            }
            (Shape::Struct(fs), V::Agg(xs)) => {
                for ((f, &(at, _)), x) in p.parts(t).iter().zip(&fs).zip(xs.iter()) {
                    self.write(f, x, &mut words[at as usize..], out)?;
                }
            }
            (Shape::Word, V::Int(i)) if matches!(t, CTy::Dom(_)) => words[0] = *i as u64,
            (Shape::Word | Shape::Struct(_), x) => {
                let s = crate::scalar(x).ok_or("a value of another kind than its type")?;
                let w = ops::words(s);
                let n = Operand::of(t).words();
                words[..n].copy_from_slice(&w[..n]);
            }
            (Shape::Handle | Shape::Union(_), _) => {
                return Err("a value of another kind than its type")
            }
        }
        Ok(())
    }
}
