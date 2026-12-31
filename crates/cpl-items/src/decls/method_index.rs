//! The scope's methods by name, the traits declaring each name, and the fns renamed from a name.

use super::{FnDecl, FnFacts, TraitDecl};
use crate::sym::{Sym, SymMap};
use crate::ty::{FnId, TraitId};
use std::collections::BTreeMap;

/// What a member name finds across a scope: each fn and trait added in row order.
/// Name-keyed maps list their entries `in_name_order`.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct MethodIndex {
    /// The library methods named each name, in row order.
    pub methods: SymMap<Vec<FnId>>,
    /// The traits declaring a method of each name, in row order.
    pub traits: SymMap<Vec<TraitId>>,
    /// The fns an `aka`, `was` or renamed argument names, by that old name, in row order.
    pub renamed: BTreeMap<String, Vec<FnId>>,
}

impl MethodIndex {
    pub fn add_fn(&mut self, f: FnId, fd: &FnDecl, x: &FnFacts) {
        if let Some(name) = x.method {
            once(self.methods.entry(name).or_default(), f);
        }
        let args = fd.aka_args.iter().map(|(n, _)| n);
        let mut old: Vec<&String> = fd.aka.iter().chain(&fd.was).chain(args).collect();
        old.sort();
        old.dedup();
        for n in old {
            once(self.renamed.entry(n.clone()).or_default(), f);
        }
    }
    pub fn add_trait(&mut self, tr: TraitId, td: &TraitDecl) {
        for name in td.methods.keys() {
            once(self.traits.entry(*name).or_default(), tr);
        }
    }
    pub fn methods_named(&self, name: Sym) -> &[FnId] {
        self.methods.get(&name).map_or(&[], Vec::as_slice)
    }
    pub fn traits_with(&self, name: Sym) -> Vec<TraitId> {
        self.traits.get(&name).cloned().unwrap_or_default()
    }
    pub fn renamed_from(&self, name: &str) -> Vec<FnId> {
        self.renamed.get(name).cloned().unwrap_or_default()
    }
}

/// Adds `x` unless a lower layer has it: a program re-signs the std items it adds rows to, whose
/// rows extend std's, and a row std already lists keeps its place.
fn once<T: PartialEq>(v: &mut Vec<T>, x: T) {
    if !v.contains(&x) {
        v.push(x);
    }
}

cpl_persist::persist!(MethodIndex {
    methods,
    traits,
    renamed,
});

impl cpl_base::show::Show for MethodIndex {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("methods", self.methods.len());
        out.count("traits", self.traits.len());
        out.count("renamed", self.renamed.len());
    }
}
