//! A check's reads of one module's answer and of one row in its item's signature, each a query
//! cut off by value: an edit that changes a module's answer or adds an item reruns only the
//! checks whose read it changed (items.md I4c).

use crate::front::answers::{ModuleAnswerOf, RowOwnersOf, SignatureOf};
use crate::linked::Scope;
use cpl_base::ids::{ItemId, ItemNo};
use cpl_base::log::{Topic, Val};
use cpl_base::show::{Names, Show, Shown};
use cpl_db::db::{Computing, DbError, Query};
use cpl_items::decls::{AliasDecl, AliasId, ConstId, LibConst, ModId, Named};
use cpl_items::sym::Sym;
use cpl_items::views;
use cpl_syntax::grammar::Decorator;
use cpl_ty::ty::{FnId, TraitId};
use std::sync::Arc;

/// What a check asks of one module's answer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum ModuleAsk {
    /// What a name means in it, exports and whether two imports make it ambiguous.
    Name(ModId, Sym),
    Names(ModId),
    Title(ModId),
    Statements(ModId),
    /// Whether it is the program's module, and the module it sits in.
    Up(ModId),
}

/// The part of a module's answer a [`ModuleAsk`] reads: `Gone` when the scope has no such module.
#[derive(Clone, PartialEq, Eq, Default)]
pub(crate) enum ModulePart {
    #[default]
    Gone,
    Name {
        named: Option<Named>,
        export: Option<(Named, bool)>,
        ambiguous: bool,
    },
    Names(Vec<(Sym, Named)>),
    Title(String),
    Statements(Vec<ItemId>),
    Up {
        program: bool,
        within: Option<ModId>,
    },
}

impl Show for ModuleAsk {
    fn show(&self, _: &dyn Names, out: &mut Shown) {
        out.field("ask", Val::Text(format!("{self:?}")));
    }
}

impl Show for ModulePart {
    fn show(&self, _: &dyn Names, _: &mut Shown) {}
}

/// `module_read((scope, ask))`: one part of a module's `module_answer`.
pub(crate) struct ModuleRead;
impl Query for ModuleRead {
    type Key = (Scope, ModuleAsk);
    type Value = ModulePart;
    const NAME: &'static str = "module_read";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, ask): &Self::Key) -> Result<ModulePart, DbError> {
        use ModuleAsk as A;
        let (A::Name(m, _) | A::Names(m) | A::Title(m) | A::Statements(m) | A::Up(m)) = *ask;
        let a = ModuleAnswerOf::at(db, scope, m)?.0;
        let Some(a) = a.as_ref() else {
            return Ok(ModulePart::Gone);
        };
        Ok(match *ask {
            A::Name(_, n) => ModulePart::Name {
                named: a.view.get(&n).copied(),
                export: a.exports.get(&n).copied(),
                ambiguous: a.ambiguous.contains(&n),
            },
            A::Names(_) => {
                ModulePart::Names(Vec::from_iter(a.view.in_name_order().map(|(n, x)| (n, *x))))
            }
            A::Title(_) => ModulePart::Title(a.name.clone()),
            A::Statements(_) => ModulePart::Statements(a.statements.clone()),
            A::Up(_) => ModulePart::Up {
                program: a.program,
                within: a.within,
            },
        })
    }
}

/// What a check asks of one row its item's signature declares.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum RowAsk {
    /// The trait and method a plain call of the fn is.
    FreeForm(FnId),
    Marked(FnId, Decorator),
    Traces(FnId),
    Alias(AliasId),
    Const(ConstId),
    /// The path of the item that declares the row numbered so.
    Path(ItemNo),
}

/// The part of a row a [`RowAsk`] reads: `Gone` when the scope declares no such row.
#[derive(Clone, PartialEq, Default)]
pub(crate) enum RowPart {
    #[default]
    Gone,
    FreeForm(Option<(TraitId, Sym)>),
    Flag(bool),
    Alias(Arc<AliasDecl>),
    Const(Arc<LibConst>),
    Path(String),
}

impl Eq for RowPart {}

impl Show for RowAsk {
    fn show(&self, names: &dyn Names, out: &mut Shown) {
        let (ask, no) = match *self {
            RowAsk::FreeForm(f) => ("free_form", f.0),
            RowAsk::Marked(f, decorator) => (decorator.name(), f.0),
            RowAsk::Traces(f) => ("traces", f.0),
            RowAsk::Alias(a) => ("alias", a.0),
            RowAsk::Const(c) => ("const", c.0),
            RowAsk::Path(no) => ("path", no),
        };
        out.field("ask", Val::Text(ask.to_string()));
        if let Some(path) = names.item(no) {
            out.item(path);
        }
    }
}

impl Show for RowPart {
    fn show(&self, _: &dyn Names, _: &mut Shown) {}
}

/// `row_read((scope, ask))`: one part of a row, from the signature of the item that declares it.
pub(crate) struct RowRead;
impl Query for RowRead {
    type Key = (Scope, RowAsk);
    type Value = RowPart;
    const NAME: &'static str = "row_read";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, ask): &Self::Key) -> Result<RowPart, DbError> {
        let owners = db.get::<RowOwnersOf>(scope)?.0;
        let owner = match *ask {
            RowAsk::FreeForm(f) | RowAsk::Marked(f, _) | RowAsk::Traces(f) => owners.of_fn(f),
            RowAsk::Alias(a) => owners.of_alias(a),
            RowAsk::Const(c) => owners.of_const(c),
            RowAsk::Path(no) => owners.of_row(no),
        };
        let Some(item) = owner else {
            return Ok(RowPart::Gone);
        };
        if let RowAsk::Path(_) = ask {
            return Ok(RowPart::Path(cpl_base::show::path_of(item)));
        }
        let sig = db.get::<SignatureOf>(&(scope.clone(), item.clone()))?.0;
        let facts = |f| sig.fns.iter().find(|r| r.0 == f).map(|r| &r.2);
        let found = match *ask {
            RowAsk::FreeForm(f) => facts(f).map(|x| RowPart::FreeForm(x.free_form)),
            RowAsk::Marked(f, d) => facts(f).map(|x| RowPart::Flag(x.marked(d))),
            RowAsk::Traces(f) => {
                facts(f).map(|x| RowPart::Flag(x.roles.contains(&super::Role::Trace)))
            }
            RowAsk::Alias(a) => (sig.aliases.iter())
                .find(|r| r.0 == a)
                .map(|r| RowPart::Alias(Arc::new(r.1.clone()))),
            RowAsk::Const(c) => (sig.consts.iter())
                .find(|r| r.0 == c)
                .map(|r| RowPart::Const(Arc::new(r.1.clone()))),
            RowAsk::Path(_) => None,
        };
        Ok(found.unwrap_or_default())
    }
}

impl super::DbItems<'_> {
    /// What `name` means in module `m`, what `m` exports as it and whether it is ambiguous there.
    fn name_in(&self, m: ModId, name: Sym) -> (Option<Named>, Option<(Named, bool)>, bool) {
        let ModulePart::Name {
            named,
            export,
            ambiguous,
        } = self.module_part(ModuleAsk::Name(m, name))
        else {
            return (None, None, false);
        };
        (named, export, ambiguous)
    }
}

impl views::Names for super::DbItems<'_> {
    fn named(&self, m: ModId, name: Sym) -> Option<Named> {
        self.name_in(m, name).0
    }
    fn export(&self, m: ModId, name: Sym) -> Option<(Named, bool)> {
        self.name_in(m, name).1
    }
    fn is_ambiguous(&self, m: ModId, name: Sym) -> bool {
        self.name_in(m, name).2
    }
    fn free_form(&self, m: ModId, name: Sym) -> Option<(TraitId, Sym)> {
        let Named::Fn(f) = self.named(m, name)? else {
            return None;
        };
        let RowPart::FreeForm(free) = self.row_part(RowAsk::FreeForm(f)) else {
            return None;
        };
        free
    }
    fn top_bindings(&self, name: Sym) -> Vec<cpl_items::decls::TopValue> {
        let key = (self.scope.clone(), super::tops::TopName(name));
        let got = self.db.get::<super::tops::TopValueRead>(&key);
        crate::answered::answered(self.db, got).0
    }
    fn names(&self, m: ModId) -> Vec<(Sym, Named)> {
        let ModulePart::Names(names) = self.module_part(ModuleAsk::Names(m)) else {
            return Vec::new();
        };
        names
    }
    fn exporters(&self, name: Sym) -> Vec<ModId> {
        let key = crate::front::answers::Exported(name);
        let got = self.db.get::<crate::front::answers::Exporters>(&key);
        crate::answered::answered(self.db, got).0
    }
    fn module_name(&self, m: ModId) -> String {
        let ModulePart::Title(name) = self.module_part(ModuleAsk::Title(m)) else {
            return String::new();
        };
        name
    }
    fn of_program(&self, mut m: ModId) -> bool {
        loop {
            let ModulePart::Up { program, within } = self.module_part(ModuleAsk::Up(m)) else {
                return false;
            };
            match (program, within) {
                (true, _) => return true,
                (false, Some(w)) => m = w,
                (false, None) => return false,
            }
        }
    }
    fn statements(&self, m: ModId) -> Vec<cpl_base::ids::ItemId> {
        let ModulePart::Statements(s) = self.module_part(ModuleAsk::Statements(m)) else {
            return Vec::new();
        };
        s
    }
}
