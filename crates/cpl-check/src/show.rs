//! Check's query keys as an agent reads them (signals.md 1a).
use crate::{BodyKey, CopyAsk};
use cpl_base::log::Val;
use cpl_base::show::{Names, Show, Shown};

impl Show for BodyKey {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.fn_.show(names, out);
        if !self.frames.is_empty() {
            self.frames.show(names, out);
        }
        if let Some(c) = self.checks {
            out.field("checks", Val::Text(format!("{c:?}")));
        }
        self.at_impl.show(names, out);
    }
}

/// The fn, which copy, and the context settings it is checked under.
impl Show for CopyAsk {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.id.show(names, out);
        out.field("copy", Val::from(self.k));
        if !self.key.is_empty() {
            self.key.show(names, out);
        }
        if let Some(c) = self.checks {
            out.field("checks", Val::Text(format!("{c:?}")));
        }
    }
}

/// The answers check gives, by their parts' counts: `dump` shows a body itself.
fn typed(t: &crate::TypedFn, names: &dyn Names, out: &mut Shown) {
    out.field("ret", Val::Text(cpl_ty::show::ty_text(&t.ret, names)));
    out.count("params", t.params.len());
    out.count("locals", t.locals.len());
}

impl Show for crate::Local {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        out.field("name", Val::Text(self.name.clone()));
        self.ty.show(names, out);
        for (k, on) in [
            ("top_level", self.top),
            ("mutable", self.mutable),
            ("fixed_type", self.fixed),
        ] {
            if on {
                out.field(k, Val::Bool(true));
            }
        }
    }
}

impl Show for crate::BodyAnswer {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        typed(&self.typed, names, out);
        out.seq("msgs", &self.msgs, names);
        out.count("lambdas", self.lambdas.len());
        out.count("copies", self.copies.len());
        out.count("domains", self.domains.len());
        out.field("per_instance", Val::Bool(self.per_instance));
    }
}

impl Show for crate::TopRead {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.count("ranges", self.ranges.len());
        out.count("domains", self.domains.len());
        out.count("lambdas", self.lambdas.len());
        out.count("lets", self.lets.len());
    }
}

impl Show for crate::InstanceAnswer {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        if let Some(t) = &self.typed {
            typed(t, names, out);
        }
        let fixed: Vec<String> = (self.fixed.iter())
            .map(|t| cpl_ty::show::ty_text(t, names))
            .collect();
        out.field("type_args", Val::Text(format!("[{}]", fixed.join(", "))));
        out.seq("msgs", &self.msgs, names);
        out.count("lambdas", self.lambdas.len());
        out.count("copies", self.copies.len());
    }
}

impl Show for crate::ConstAnswer {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        self.row.show(names, out);
        out.count("lambdas", self.lambdas.len());
    }
}

impl Show for crate::Uses {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.field("name", Val::Text(self.name.clone()));
        out.count("requires", self.requires.len());
        out.count("calls", self.calls.len());
        out.count("holes", self.holes.len());
        out.count("grows", self.grows.len());
    }
}

impl Show for crate::Inherited {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        out.count("requires", self.requires.len());
        out.seq("decided", &self.decided, names);
    }
}

impl Show for crate::ConstError {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        match self {
            crate::ConstError::Open => out.field("error", Val::Str("open_type")),
            crate::ConstError::Pending => out.field("error", Val::Str("pending")),
            crate::ConstError::Failed(m) => m.show(names, out),
        }
    }
}
