//! A module's forms read against its own `Syms`, renumbered into the declarations' `Syms`: what
//! lets each std module be read alone and the reads be joined in any order.
use super::super::forms::*;
use crate::sym::Sym;

/// Puts each `Sym` of a form read against one `Syms` into another: `to[s.0]` is `s` there.
pub(crate) trait Resym {
    fn resym(&mut self, to: &[Sym]);
}

impl Resym for Sym {
    fn resym(&mut self, to: &[Sym]) {
        *self = to[self.0 as usize];
    }
}

impl<T: Resym> Resym for Vec<T> {
    fn resym(&mut self, to: &[Sym]) {
        self.iter_mut().for_each(|x| x.resym(to));
    }
}

impl<T: Resym> Resym for Option<T> {
    fn resym(&mut self, to: &[Sym]) {
        if let Some(x) = self {
            x.resym(to);
        }
    }
}

impl Resym for TyForm {
    fn resym(&mut self, to: &[Sym]) {
        match self {
            TyForm::Written(_) | TyForm::Param(_) | TyForm::SelfTy => {}
            TyForm::SelfAssoc(s) => s.resym(to),
            TyForm::Named(s, args) => {
                s.resym(to);
                args.resym(to);
            }
            TyForm::Record(fs) => fs.iter_mut().for_each(|(s, t)| {
                s.resym(to);
                t.resym(to);
            }),
        }
    }
}

impl Resym for BoundForm {
    fn resym(&mut self, to: &[Sym]) {
        self.param.resym(to);
        self.tr.resym(to);
    }
}

impl Resym for ParamForm {
    fn resym(&mut self, to: &[Sym]) {
        self.name.resym(to);
        self.label.resym(to);
        self.ty.resym(to);
    }
}

impl Resym for FnForm {
    fn resym(&mut self, to: &[Sym]) {
        self.name.resym(to);
        self.generics.resym(to);
        self.value_params.resym(to);
        self.bounds.resym(to);
        self.params.resym(to);
        self.ret.resym(to);
        if let Some((_, from)) = &mut self.lends {
            from.iter_mut().for_each(|(s, _)| s.resym(to));
        }
        self.uses.resym(to);
        if let BodyForm::Synth(b) = &mut self.body {
            b.resym(to);
        }
    }
}

impl Resym for crate::synth::SynthBody {
    fn resym(&mut self, to: &[Sym]) {
        use crate::synth::SynthBody as B;
        match self {
            B::EqFields(fs) | B::LtFields(fs) => fs.resym(to),
            B::EachField { method, fields }
            | B::MadeEach { method, fields }
            | B::MadeStatic { method, fields }
            | B::PackFields { method, fields } => {
                method.resym(to);
                fields.resym(to);
            }
            B::VariantByTag { method, variants } => {
                method.resym(to);
                variants.iter_mut().for_each(|(s, ..)| s.resym(to));
            }
            B::VariantName { method, variants } => {
                method.resym(to);
                variants.iter_mut().for_each(|(s, _)| s.resym(to));
            }
            B::Getter(s) | B::ProductCount { count: s, .. } => s.resym(to),
            B::Without { added, kept } => {
                added.resym(to);
                kept.resym(to);
            }
            B::ProductNth {
                nth: a,
                count,
                fields,
            }
            | B::ProductOrd {
                ord: a,
                count,
                fields,
            } => {
                a.resym(to);
                count.resym(to);
                fields.resym(to);
            }
            B::EnumToInt(vs) => vs.resym(to),
            B::IntToEnum { check, variants } => {
                check.resym(to);
                variants.resym(to);
            }
            B::SelfValue | B::EnumCount(_) => {}
        }
    }
}

impl Resym for FieldForm {
    fn resym(&mut self, to: &[Sym]) {
        self.name.resym(to);
        self.ty.resym(to);
    }
}

impl Resym for LetForm {
    fn resym(&mut self, to: &[Sym]) {
        self.name.resym(to);
        self.ty.resym(to);
    }
}

impl Resym for StructForm {
    fn resym(&mut self, to: &[Sym]) {
        self.name.resym(to);
        self.generics.resym(to);
        self.value_params.resym(to);
        self.generic_defaults.resym(to);
        self.bounds.resym(to);
        self.fields.resym(to);
        self.methods.resym(to);
        self.laws.resym(to);
        self.lets.resym(to);
        self.consts.iter_mut().for_each(|(s, ..)| s.resym(to));
        self.domains.iter_mut().for_each(|(s, _)| s.resym(to));
    }
}

impl Resym for VariantForm {
    fn resym(&mut self, to: &[Sym]) {
        self.name.resym(to);
        self.fields.resym(to);
    }
}

impl Resym for EnumForm {
    fn resym(&mut self, to: &[Sym]) {
        self.name.resym(to);
        self.generics.resym(to);
        self.variants.resym(to);
        self.methods.resym(to);
    }
}

impl Resym for AssocForm {
    fn resym(&mut self, to: &[Sym]) {
        self.name.resym(to);
        self.bounds.resym(to);
        self.default.resym(to);
    }
}

impl Resym for TraitForm {
    fn resym(&mut self, to: &[Sym]) {
        self.name.resym(to);
        self.generics.resym(to);
        self.generic_defaults.resym(to);
        self.supers.resym(to);
        self.wheres.resym(to);
        self.assoc.resym(to);
        self.methods.resym(to);
        self.laws.resym(to);
    }
}

impl Resym for ImplForm {
    fn resym(&mut self, to: &[Sym]) {
        self.generics.resym(to);
        self.bounds.resym(to);
        self.trait_.resym(to);
        self.self_ty.resym(to);
        self.assoc.iter_mut().for_each(|(s, _, t)| {
            s.resym(to);
            t.resym(to);
        });
        self.methods.resym(to);
        self.lets.resym(to);
    }
}

impl Resym for AliasForm {
    fn resym(&mut self, to: &[Sym]) {
        self.name.resym(to);
        self.generics.resym(to);
    }
}

impl Resym for Form {
    fn resym(&mut self, to: &[Sym]) {
        match self {
            Form::Fn(f) => f.resym(to),
            Form::Struct(s) => s.resym(to),
            Form::Enum(e) => e.resym(to),
            Form::Trait(t) => t.resym(to),
            Form::Impl(i) => i.resym(to),
            Form::Alias(a) => a.resym(to),
            Form::Const { name, .. } => name.resym(to),
            Form::Context { name, fields } => {
                name.resym(to);
                fields.resym(to);
            }
            Form::Domain(_) | Form::Use(_) | Form::Stmt(_) | Form::Other(_) => {}
        }
    }
}
