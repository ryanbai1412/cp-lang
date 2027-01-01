//! A library's layer made again from its answers (items.md A3 (e)): what a program's layer
//! reads of it beside its declarations, written with no map and no tree.
use super::layer::Layer;
use super::{Answers, BadAnswers, Decls, Form, ModId, Named, Prepared, Reader};
use super::{ItemRows, LibFacts, ModuleAnswer, Signature};
use crate::sym::Syms;
use crate::syntax_ref::Syntax;
use cpl_base::ids::ItemId;
use cpl_syntax::ast::AstNode as _;
use std::collections::BTreeSet;
use std::sync::Arc;

/// A cached library may include generator roles from modules the program
/// never imported. Keep the scope's claims consistent with its role table.
pub(super) fn retain_claims(d: &mut Decls) {
    let visible = |s: &super::StructId| d.seen(d.structs[s].module);
    let recipe = d.roles.recipe.filter(visible);
    let comprehension = d.roles.comprehension.filter(visible);
    if recipe != d.roles.recipe
        || comprehension != d.roles.comprehension
        || d.claims.members.iter().any(|(_, s)| !visible(s))
    {
        let mut claims = (*d.claims).clone();
        claims.retain(|s| visible(&s));
        d.claims = Arc::new(claims);
    }
    d.roles.recipe = recipe;
    d.roles.comprehension = comprehension;
}

/// What a program's layer reads of a library beside its declarations (A3 (c)).
#[derive(Clone, PartialEq, Default)]
pub struct LayerFacts {
    /// Each module's own names, by name.
    pub own: Vec<Vec<(String, Named)>>,
    /// Each module's public names, sorted.
    pub public: Vec<Vec<String>>,
    /// The record shapes, row bounds and `without` forms the library writes, sorted.
    pub shapes: Vec<Vec<String>>,
    pub rows: Vec<Vec<String>>,
    pub forms: Vec<crate::records::Form>,
    /// Each record shape the library writes, with the modules that write it, by shape.
    pub writers: Vec<(Vec<String>, Vec<ModId>)>,
    pub variadics: Vec<(String, Vec<String>)>,
    /// The core's first item, where its record forms are read, and its `use` lines.
    pub core_first: Option<ItemId>,
    pub core_uses: Vec<crate::decls::forms::UseForm>,
    /// Each module's rule items (`rules::rule_form`), in order.
    pub rule_items: Vec<Vec<ItemId>>,
    /// Their trees, written as their text.
    pub rule_syntax: Syntax,
}

impl LayerFacts {
    /// `p`'s, its rule items' trees taken from `mods`, the modules it was made of.
    pub fn of(p: &Prepared, mods: &[crate::modules::Module]) -> LayerFacts {
        let rule_items: Vec<Vec<ItemId>> = (p.rules.iter())
            .map(|fs| fs.iter().map(|(i, _)| i.clone()).collect())
            .collect();
        let ruled: BTreeSet<&ItemId> = rule_items.iter().flatten().collect();
        let trees = (mods.iter().flat_map(|m| m.items.iter()))
            .filter(|it| ruled.contains(&it.id))
            .map(|it| (it.id.clone(), it.item.syntax().clone()));
        let own = (p.own.iter()).map(|m| {
            let mut v: Vec<(String, Named)> = m.iter().map(|(n, x)| (n.clone(), *x)).collect();
            v.sort_by(|a, b| a.0.cmp(&b.0));
            v
        });
        let public = (p.public.iter()).map(|m| {
            let mut v: Vec<String> = m.iter().cloned().collect();
            v.sort();
            v
        });
        let mut writers: Vec<(Vec<String>, Vec<ModId>)> = (p.writers.iter())
            .map(|(s, by)| (s.clone(), by.clone()))
            .collect();
        writers.sort_by(|a, b| a.0.cmp(&b.0));
        LayerFacts {
            own: own.collect(),
            public: public.collect(),
            shapes: p.shapes.clone(),
            rows: p.rows.clone(),
            forms: p.forms.clone(),
            writers,
            variadics: p.variadics.clone(),
            core_first: p.core_first.clone(),
            core_uses: p.core_uses.clone(),
            rule_syntax: Syntax::of_items(trees),
            rule_items,
        }
    }
}

impl Prepared {
    /// A library's layer from its declarations' answers and `facts`. Its own read forms are
    /// not among them: only std's groups read those, and a program reads `rules`.
    pub fn rebuilt(a: Answers<'_>, facts: &LayerFacts) -> Result<Prepared, BadAnswers> {
        let mut d = Decls::rebuilt(a)?;
        let f = facts;
        let written = (&f.shapes[..], &f.rows[..], &f.forms[..]);
        let records = record_forms(f.core_first.as_ref(), written, &mut d.syms);
        let mut rules = Vec::new();
        for items in &f.rule_items {
            let mut fs = Vec::new();
            for i in items {
                let it = (f.rule_syntax.tree(i).cloned())
                    .and_then(cpl_syntax::ast::Item::cast)
                    .ok_or_else(|| BadAnswers(format!("rule item {i:?}: no tree")))?;
                let mut reader = Reader {
                    syms: &mut d.syms,
                    unread: Vec::new(),
                };
                fs.extend(reader.item(&it).0.map(|form| (i.clone(), form)));
            }
            rules.push(fs);
        }
        let own = f.own.iter().map(|m| m.iter().cloned().collect());
        let public = f.public.iter().map(|m| m.iter().cloned().collect());
        Ok(Prepared {
            read: Arc::default(),
            rules: Arc::new(rules),
            d,
            own: Layer::over(vec![Arc::new(own.collect())]),
            public: Layer::over(vec![Arc::new(public.collect())]),
            shapes: f.shapes.clone(),
            rows: f.rows.clone(),
            forms: f.forms.clone(),
            records,
            writers: f.writers.iter().cloned().collect(),
            variadics: f.variadics.clone(),
            core_first: f.core_first.clone(),
            core_uses: f.core_uses.clone(),
        })
    }
}

/// The record shapes, row bounds and `without` forms a library writes.
type Written<'a> = (
    &'a [Vec<String>],
    &'a [Vec<String>],
    &'a [crate::records::Form],
);

/// The core's generated declarations: each record shape's struct, each row bound's trait and
/// each `without` form's trait (R02.5.2, R08.4.1), each its own item of the core named by its
/// content (`(lo:, hi:)`), so its id is the same whatever else the program writes (items.md 2c).
pub(super) fn record_forms(
    at: Option<&ItemId>,
    (shapes, rows, forms): Written<'_>,
    syms: &mut Syms,
) -> Vec<(ItemId, Form)> {
    let Some(at) = at else {
        return Vec::new();
    };
    let records = crate::records::Records {
        shapes: shapes.to_vec(),
        rows: rows.to_vec(),
        forms: forms.to_vec(),
        variadics: Vec::new(),
    };
    records.made(at, syms)
}

/// What loading a library reads once, beside its items' signatures and its modules' answers.
#[derive(Clone, PartialEq, Default)]
pub struct LibAnswers {
    /// The items whose signatures make it, in item order (sorted, so searched by halves).
    pub items: Vec<ItemId>,
    /// How many modules it has: its module answers are `0..modules`.
    pub modules: usize,
    /// The syntax its rows name.
    pub syntax: Syntax,
    pub facts: LibFacts,
    pub layer: LayerFacts,
}

impl LibAnswers {
    /// `p`'s, made of the modules `mods`.
    pub fn of(p: &Prepared, mods: &[crate::modules::Module]) -> LibAnswers {
        LibAnswers {
            items: ItemRows::of(&p.d).items().cloned().collect(),
            modules: p.d.module_names.len(),
            syntax: p.d.syntax.clone(),
            facts: LibFacts::of(&p.d),
            layer: LayerFacts::of(p, mods),
        }
    }
}

impl Prepared {
    /// The library `lib` says, with `items`' signatures (in `lib.items` order) and `modules`'
    /// answers.
    pub fn loaded(
        lib: &LibAnswers,
        items: &[(ItemId, Arc<Signature>)],
        modules: &[ModuleAnswer],
    ) -> Result<Prepared, BadAnswers> {
        if !(items.iter().map(|(i, _)| i)).eq(&lib.items) {
            return Err(BadAnswers("the signatures are not its items'".into()));
        }
        if modules.len() != lib.modules {
            return Err(BadAnswers(format!(
                "{} module answers for {} modules",
                modules.len(),
                lib.modules
            )));
        }
        let answers = Answers {
            syntax: lib.syntax.clone(),
            items,
            modules,
            facts: &lib.facts,
        };
        Prepared::rebuilt(answers, &lib.layer)
    }
}

impl cpl_base::show::Show for LibAnswers {
    fn show(&self, _: &dyn cpl_base::show::Names, out: &mut cpl_base::show::Shown) {
        out.count("items", self.items.len());
        out.count("modules", self.modules);
        out.count(
            "rule_items",
            self.layer.rule_items.iter().map(Vec::len).sum(),
        );
    }
}

/// The core module's first item and `use` lines.
pub(super) fn core_facts(
    core: &crate::modules::Module,
) -> (Option<ItemId>, Vec<crate::decls::forms::UseForm>) {
    let uses = (core.items.iter())
        .filter_map(|it| {
            let Some(cpl_syntax::ast::Decl::Use(u)) = it.item.decl() else {
                return None;
            };
            Some(crate::decls::forms::UseForm::read(it.item.is_pub(), &u))
        })
        .collect();
    (core.items.first().map(|it| it.id.clone()), uses)
}
