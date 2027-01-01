//! One instance as its key alone makes it (`instance`, ir.md 2b), and what a job's reach takes
//! from each instance it numbers.

use crate::{unlowered, Inputs, Instance, Linker};
use cpl_base::msg::Msg;
use cpl_ir::ir::FuncKey;
use cpl_ir::prog::InstKey;
use cpl_ir::whole::Dom;
use cpl_ty::ty::DomId;
use std::collections::BTreeMap;

/// Instance `key` as its key alone makes it, with no job, and what making it met that the
/// job's program holds: the domains and bodies it reached and what link said. The shapes of
/// its types are not kept: each is its type's alone, taken again by whoever reads it. No
/// instance where link refused it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Made {
    pub(crate) inst: Option<Instance>,
    pub(crate) errors: Vec<Msg>,
    growth: Vec<cpl_ir::prog::Growth>,
    pub(crate) domains: BTreeMap<DomId, Dom>,
    pub(crate) reached: Vec<FuncKey>,
    /// Whether making it read a body its home lacks: then it is the job's to make.
    pub reads_job: bool,
}

impl cpl_base::show::Show for Made {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        let callees = self.inst.as_ref().map_or(0, |i| i.callees.len());
        out.field("made", cpl_base::log::Val::Bool(self.inst.is_some()));
        out.count("callees", callees);
        out.count("errors", self.errors.len());
        out.field("reads_job", cpl_base::log::Val::Bool(self.reads_job));
    }
}

/// Instance `key`, made from its body, the bodies its domains are declared in and the answers
/// it reads by key: callees and consts by its own numbers, for a job's reach to number.
pub fn instance(v: Inputs, key: &InstKey) -> Made {
    let mut l = Linker::new(v);
    l.type_globals(0..l.top.globals.len());
    let inst = match l.body(&key.func) {
        Some(body) => l.instance(key, &body),
        None => {
            l.errors.push(unlowered(&key.func));
            None
        }
    };
    Made {
        inst,
        errors: l.errors,
        growth: l.growth,
        reads_job: l.cache.taken.reads_job,
        domains: l.cache.taken.domains,
        reached: l.cache.taken.reached,
    }
}

impl Linker<'_> {
    /// Takes what making instance `key` met into the job's program: its errors, domains,
    /// reached bodies, the consts its body reads and the shapes of the types it holds.
    pub(crate) fn take_made(&mut self, key: &InstKey, m: &Made) {
        let func = &key.func;
        for g in &m.growth {
            if !self.growth.contains(g) {
                self.growth.push(g.clone());
            }
        }
        for e in &m.errors {
            if !self.errors.contains(e) {
                self.errors.push(e.clone());
            }
        }
        let taken = &mut self.cache.taken;
        for (i, d) in &m.domains {
            if !taken.domains.contains_key(i) {
                self.v.decls.add_dom(i);
                taken.domains.insert(i.clone(), d.clone());
            }
        }
        for k in &m.reached {
            if !taken.reached.contains(k) {
                taken.reached.push(k.clone());
            }
        }
        if let Some(i) = &m.inst {
            let f = &i.func;
            let tys = f
                .locals
                .iter()
                .chain([&f.ret])
                .chain(f.region.as_ref().map(|(_, t)| t));
            tys.for_each(|t| self.shape_all(t, key.checks));
            let reads = &mut self.cache.const_reads;
            reads
                .entry(func.clone())
                .or_insert_with(|| i.consts.clone());
        }
    }
}

impl Made {
    /// The refusal when a size read names a type with no domain.
    pub fn no_domain(&self) -> Msg {
        match &self.inst {
            Some(i) => cpl_base::unbuilt::Unbuilt::DomainTypeArg {
                func: i.func.shown.clone(),
                domain: None,
            }
            .into(),
            None => Msg::internal("missing instance while threading sizes"),
        }
    }
}
