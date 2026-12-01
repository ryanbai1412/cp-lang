//! The four views a layer fn reads instead of the whole program (handbook/design/next/
//! incremental.md, "The whole-program inputs, one by one"). The query database implements each
//! with per-item queries; today `Decls`, `SetAdds` and the lowered fns implement them, and a
//! test can with a map. A layer fn whose step is done takes these, never `&Decls` or a map of
//! every fn.
use crate::decls::{
    AliasDecl, AliasId, ConstId, Decls, FnDecl, ImplDecl, LibConst, ModId, Named, Role, Roles,
    StructDecl, Sugar, TraitDecl,
};
use crate::sym::Sym;
use cpl_next_base::msg::Msg;
use cpl_next_ir::ir::{Func, FuncKey};
use cpl_next_ir::ty::{FnId, FnRef, SetAdds, SetTy, StructId, TraitId, Ty};
use cpl_next_ir::whole::GlobalId;
use cpl_next_syntax::grammar::{Decorator, RoleMember};
use std::collections::HashMap;

/// The part of the signatures a written type is converted against, each table read by key.
/// Decls reads it while it is still building the rest of the signatures.
pub trait TypeTables: Texts + Shapes + RoleStructs {
    fn alias(&self, id: AliasId) -> &AliasDecl;
    fn konst(&self, id: ConstId) -> &LibConst;
    /// The core type written `n`: `Int`, `Raw`.
    fn core_type(&self, n: crate::sym::Sym) -> Option<crate::decls::CoreType>;
    /// The value the program's top level binds as `name`, when it binds one: a value, not an item.
    fn top_value(
        &self,
        name: crate::sym::Sym,
    ) -> Option<(cpl_next_ir::ty::TopValueId, crate::decls::TopValue)>;
    /// Binary operator `op`'s fn, which `type_of(+)` names.
    fn operator(&self, op: crate::sym::Sym) -> Option<FnId>;
    /// `Domain`'s getter `m`, which a range type's end `D.m` names.
    fn getter(&self, m: crate::sym::Sym) -> Option<FnId>;
}

/// The declarations filling the language roles (R11.6.1) and the rows `@operator`, `@literal`
/// and the fn marks add, each read by key.
pub trait RoleRows: RoleStructs {
    /// The trait filling role `r`: iteration, positions, order, convert.
    fn role_trait(&self, r: Role) -> Option<TraitId>;
    /// The fn filling role `r`: `print`, `todo`, the string literal's builder.
    fn role_fn(&self, r: Role) -> Option<FnId>;
    /// Whether fn `f` is marked `@d`: `@input`, `@index`, `@pattern`, `@from_op` or `@coerce`.
    fn marked(&self, f: FnId, d: Decorator) -> bool;
    /// Binary operator `op`'s fn, its `@operator` trait's fn of two operands.
    fn binary_operator(&self, op: Sym) -> Option<FnId>;
    /// Unary operator `op`'s fn, its `@operator` trait's fn of one operand.
    fn unary_operator(&self, op: Sym) -> Option<FnId>;
    /// The `@operator(op)` traits, in the order core declares them.
    fn operator_traits(&self, op: Sym) -> Vec<TraitId>;
    /// The fn an `@operator` trait's operator calls: its first declared (R06.4.12).
    fn operator_method(&self, tr: TraitId) -> Option<(Sym, FnId)>;
    /// The trait `@literal(op)` marks: `[]` a list literal builds through, `[;]` an array fill.
    fn literal_trait(&self, op: Sym) -> Option<TraitId>;
    /// Trait `tr`'s yielding method every impl writes: the iteration role's walk.
    fn walk(&self, tr: TraitId) -> Option<(Sym, FnId)>;
    /// Trait `tr`'s yielding method with a default body (`each`), which an impl may write.
    fn own_walk(&self, tr: TraitId) -> Option<(Sym, FnId)>;
    /// Role member `m`'s name and fn in its role's trait: `MemoTable`'s `get` and `set`.
    fn role_member(&self, m: RoleMember) -> Option<(Sym, FnId)>;
    /// Whether `tr` is an `@operator` trait.
    fn is_operator_trait(&self, tr: TraitId) -> bool;
    /// The operator `tr`'s `@operator(op)` gives: `**` for `Pow`.
    fn operator_of(&self, tr: TraitId) -> Option<Sym>;
}

/// Every fn a mark or a many-fn role names: a scan of all such items, so a holder of it is a
/// whole-program input until each search it serves has an index keyed by more than the mark
/// (decisions.md 686).
pub trait Marks {
    /// The fns filling a role many fns fill: `@role(trace)`'s.
    fn role_fns(&self, r: Role) -> &[FnId];
    /// The fns marked `@d`: `@input`, `@index`, `@pattern`, `@from_op` or `@coerce`.
    fn marked_fns(&self, d: Decorator) -> &[FnId];
}

/// The searches the `@index`, `@coerce` and `@from_op` marks serve, each keyed by the type or
/// struct it is for, not by the mark alone (decisions.md 686).
pub trait MarkSearches {
    /// The `@index` fns a value of type `on` indexes through: those whose `self` is `on`'s struct,
    /// and those whose `self` is no struct, in declaration order.
    fn index_fns(&self, on: &Ty) -> &[FnId];
    /// The struct the first `@index` fn of `params` parameters on any `self` takes first:
    /// `Range` for one (R07.4.17).
    fn index_key(&self, params: usize) -> Option<StructId>;
    /// Whether an `@index` fn cuts an `s` from a source of another type: `s` is a view (R07.4.5).
    fn index_view(&self, s: StructId) -> bool;
    /// The `@coerce` fn from a `from` to a `to` (R04.8.10).
    fn coercion(&self, from: StructId, to: StructId) -> Option<FnId>;
    /// `s`'s `@from_op` fns, in declaration order (R08.1.9).
    fn marked_from_op(&self, s: StructId) -> &[FnId];
    /// Whether `f` fills the trace role: events reach it after checking (contract 8).
    fn traces(&self, f: FnId) -> bool;
    /// The `@pattern` fn whose result is `s`: the one a pattern over an `s` matches through.
    fn pattern_of(&self, s: StructId) -> Option<FnId>;
}

/// The structs filling the language roles, which a written type converts through: `?T` the
/// option role's, `[D]T` the array role's.
pub trait RoleStructs {
    /// The struct filling role `r`: `Optional`, `List`, the `@role(cuts)` struct.
    fn role_struct(&self, r: Role) -> Option<StructId>;
}

/// The struct `roles` and `sugar` say fills role `r`.
pub(crate) fn role_struct_of(roles: &Roles, sugar: &Sugar, r: Role) -> Option<StructId> {
    match r {
        Role::Option => roles.option,
        Role::Recipe => roles.recipe,
        Role::Cuts => roles.cut,
        Role::Pack => roles.pack,
        Role::Interactor => roles.interactor,
        Role::List => sugar.list,
        Role::Str => sugar.str,
        Role::Map => sugar.map,
        Role::Array => sugar.array,
        _ => None,
    }
}

/// The shapes of the structs, each read by key: a struct's sets, defaults, fields and variants,
/// its siblings by arity, and the tuple, record and `@member` structs a written type names.
pub trait Shapes: Texts {
    /// How many set parameters struct `s` has, so a struct named in a type gets its own.
    fn n_sets(&self, s: StructId) -> usize;
    /// Struct `s`'s `const P: Int` parameters, each given a constant (R08.2.4).
    fn value_params(&self, s: StructId) -> &[usize];
    /// Each of struct `s`'s type parameters' default, when it declares any.
    fn struct_defaults(&self, s: StructId) -> Option<&Vec<Option<Ty>>>;
    /// The parameters of struct `s` that are each value's own domain, by name, with the domain
    /// a value it makes takes (R04b.1.7).
    fn owned_params(&self, s: StructId) -> Vec<(usize, &str, Ty)>;
    /// The struct of `s`'s name with `n` type parameters, else `s` (R02.11.4).
    fn by_arity(&self, s: StructId, n: usize) -> StructId;
    /// Core's `@role(tuple)` struct with `n` fields; `None` past the widest, where a longer tuple
    /// nests its last parts.
    fn tuple(&self, n: usize) -> Option<StructId>;
    /// The record struct with these field names, in this order.
    fn record(&self, fields: &[Sym]) -> Option<StructId>;
    /// Record `s`'s field names, or `None` when `s` is not a record.
    fn record_fields(&self, s: StructId) -> Option<Vec<Sym>>;
    /// The names of struct `s`'s fields, in order.
    fn field_names(&self, s: StructId) -> Vec<Sym>;
    /// The `@member(m)` struct.
    fn member(&self, m: Sym) -> Option<StructId>;
    /// Which of enum `e`'s variants is named `name`.
    fn variant(&self, e: StructId, name: Sym) -> Option<usize>;
    /// `Tagged<Str>` written in a body: its arguments, the defaults filling those left off.
    fn with_defaults_of(&self, s: StructId, given: &[Ty]) -> Vec<Ty> {
        let mut given = given.to_vec();
        if !given.is_empty() {
            crate::decls::fill_defaults(self.struct_defaults(s), &mut given);
        }
        given
    }
}

/// `text(Sym)`: the text a name was written with, for showing it.
/// Where a site is in the program's source, for traces and checks that fail at a line.
pub trait Lines {
    /// The program line `at` is on; 0 for a site in std or another library (Rtrace.1).
    fn program_line(&self, at: &cpl_next_base::ids::SourceId) -> u32;
}

pub trait Texts {
    fn text(&self, s: Sym) -> &str;
}

/// What each declared item uses that the slice does not build: the checker says it once a call
/// reaches the item. Link never takes it, so no diagnostic reaches link through its views.
pub trait ItemErrors {
    /// What fn `f`'s signature uses that the slice does not build.
    fn fn_errors(&self, f: FnId) -> &[Msg];
    /// What struct `s`'s declaration uses that the slice does not build.
    fn struct_errors(&self, s: StructId) -> &[Msg];
    /// What trait `t`'s declaration uses that the slice does not build.
    fn trait_errors(&self, t: TraitId) -> &[Msg];
    /// What module `m` says of itself, once wherever its items are reached.
    fn module_errors(&self, m: ModId) -> &[Msg];
}

impl ItemErrors for Decls {
    fn fn_errors(&self, f: FnId) -> &[Msg] {
        self.item_errors.of_fn(f)
    }
    fn struct_errors(&self, s: StructId) -> &[Msg] {
        self.item_errors.of_struct(s)
    }
    fn trait_errors(&self, t: TraitId) -> &[Msg] {
        self.item_errors.of_trait(t)
    }
    fn module_errors(&self, m: ModId) -> &[Msg] {
        &self.module_errors[m.0]
    }
}

/// One declared item by its id: a layer that reads only these holds no whole-program value.
pub trait Items: Texts {
    /// The signature ranges filled after the top-level `let` of `item`.
    fn ranges_after(&self, item: &cpl_next_base::ids::ItemId) -> Vec<&crate::decls::TopRange>;
    fn f(&self, id: FnId) -> &FnDecl;
    fn s(&self, id: StructId) -> &StructDecl;
    fn t(&self, id: TraitId) -> &TraitDecl;
    /// Impl `i`, an index into the program's impls.
    fn imp(&self, i: crate::decls::ImplId) -> &ImplDecl;
    /// Where impl `i` is among the impls, in the order they were built.
    fn impl_row(&self, i: crate::decls::ImplId) -> usize;
    /// Context `id`'s key: its item and its place among that item's contexts, which an edit
    /// elsewhere leaves as it was.
    fn context_key(&self, id: crate::decls::ContextId) -> &cpl_next_base::ids::ItemKey;
    /// Context `id`, declared by `context` (R09.1.1).
    fn context(&self, id: crate::decls::ContextId) -> &crate::decls::ContextDecl;
    /// The name of top-level value `g`, for showing a range type that ends at it.
    fn top_name(&self, g: cpl_next_ir::ty::TopValueId) -> Option<Sym>;
    /// The impls of `tr`, by index, in order, found or not (see `live`).
    fn impls_by_trait(&self, tr: TraitId) -> &[crate::decls::ImplId];
    /// The impl rows domain `k` has beyond decls' own impls, made from its id alone: a
    /// body's or a result's domain is a domain through the same rows (structure.md change 1b,
    /// `domain`). Decls' impls already hold a declared domain's.
    fn dom_rows(&self, k: &cpl_next_ir::ty::DomId) -> Vec<ImplDecl>;
    /// The impls of `tr` in the order a type takes them, once they are ranked.
    fn ranked(&self, tr: TraitId) -> Option<&[crate::decls::ImplId]>;
    /// The impls that write a fn named `name`, by index.
    fn impls_named(&self, name: Sym) -> &[crate::decls::ImplId];
    /// Whether a lookup may find impl `i` (R11.3.4).
    fn live(&self, i: crate::decls::ImplId) -> bool;
    /// The fns item `item` writes, in the order they were declared.
    fn fns_of(&self, item: &cpl_next_base::ids::ItemId) -> &[FnId];
    /// The traits with an impl whose head may fit `t`, ascending, each once: a struct's own
    /// impls and the impls headed by anything else (a type not known yet may fit every impl).
    fn impl_traits(&self, t: &Ty) -> Vec<TraitId>;
    /// Where context `c` was built, as `Keys` places a fn: what orders contexts.
    /// Where each declaration was built: module order, then the order it is written in,
    /// whatever number its id got (contracts/02-declarations.md, "Ids").
    fn fn_place(&self, f: FnId) -> usize;
    fn struct_place(&self, s: StructId) -> usize;
    fn trait_place(&self, t: TraitId) -> usize;
    fn context_place(&self, c: crate::decls::ContextId) -> usize;
}

/// `signature(ItemId)`: what an item declares, never its body.
pub trait Signatures: TypeTables + Items + RoleRows {
    /// The id of a name written `text`, if any table holds it.
    fn sym(&self, text: &str) -> Option<crate::sym::Sym>;
    /// The traits that declare a method `name`, by id (`traits(name)`, indexed from the
    /// signatures).
    fn traits_with(&self, name: Sym) -> Vec<TraitId>;
}

/// `names(ModId)`: what a module-level name means, keyed by the module and the interned name
/// (C's name resolution reads it; text becomes a `Sym` only through `Syms`). Every answer is an
/// id, rendered through `Texts` for display only.
pub trait Names {
    fn named(&self, m: ModId, name: Sym) -> Option<Named>;
    /// What module `m` exports as `name`, and whether it is `pub`.
    fn export(&self, m: ModId, name: Sym) -> Option<(Named, bool)>;
    /// Whether two of module `m`'s `use` lines import `name` as different items (R08.1.4).
    fn is_ambiguous(&self, m: ModId, name: Sym) -> bool;
    /// The trait and method a plain call `name(x, ..)` in module `m` is, when `name` is a
    /// `@free_form` method of a trait in `m`'s view: the call is `x.name(..)` (R01.10.1).
    fn free_form(&self, m: ModId, name: Sym) -> Option<(TraitId, Sym)>;
    fn fn_named(&self, m: ModId, name: Sym) -> Option<FnId> {
        match self.named(m, name) {
            Some(Named::Fn(f)) => Some(f),
            _ => None,
        }
    }
    fn struct_named(&self, m: ModId, name: Sym) -> Option<StructId> {
        match self.named(m, name) {
            Some(Named::Struct(s)) => Some(s),
            _ => None,
        }
    }
    /// The program's top-level value `name` binds, the last one bound under it.
    fn top_value(&self, m: ModId, name: Sym) -> Option<cpl_next_ir::ty::TopValueId>;
    /// Module `m`'s names, for closest-name candidates: one module's answer.
    fn names(&self, m: ModId) -> Vec<(Sym, Named)>;
    /// The std modules that export `name` as `pub`, in module order: where a `use` fix
    /// finds it.
    fn exporters(&self, name: Sym) -> Vec<ModId>;
    /// Module `m`'s dotted name (`std.seq`).
    fn module_name(&self, m: ModId) -> &str;
    /// Whether `m` is the program or an inline module inside it.
    fn of_program(&self, m: ModId) -> bool;
    /// Module `m`'s top-level items in order, when it is the program: what its run runs.
    fn statements(&self, m: ModId) -> &[cpl_next_base::ids::ItemId];
}

/// What a fn's signature says beyond its decl, keyed by the fn.
pub trait FnFacts {
    /// A read-only method that may still write its receiver's `@cache` fields.
    fn writes_cache(&self, f: FnId) -> bool;
    /// The other fns of `first`'s name, which a call's labels choose between (R06.1.6).
    fn overloads(&self, first: FnId) -> &[FnId];
    /// The params of `f` whose type is a domain.
    fn domain_params(&self, f: FnId) -> &[usize];
    /// The params of `f` that are one value each, read as an `Int` (`P` of `Mod<P>`).
    fn value_params(&self, f: FnId) -> &[usize];
    /// The params of `f` whose type is ordered.
    fn ordered_params(&self, f: FnId) -> &[usize];
    /// The `.clear` of `@memo` fn `f`.
    fn memo_clear(&self, f: FnId) -> Option<FnId>;
    /// Whether `f`'s return type has holes its body fills.
    fn ret_hole(&self, f: FnId) -> bool;
    /// Whether fn `f` was refused as declared, so a call of it is downstream of that error.
    fn refused(&self, f: FnId) -> bool;
    /// Whether fn `f` was rejected as declared, so its body is not checked.
    fn body_rejected(&self, f: FnId) -> bool;
    /// Whether trait `tr`'s argument `j` may be a domain in some impl.
    fn arg_may_be_domain(&self, tr: TraitId, j: usize) -> bool;
}

/// What the program's domains are, keyed by name or id.
pub trait DomFacts {
    /// The domain a top-level `domain` line names `name`.
    fn top_dom(&self, name: Sym) -> Option<&Ty>;
    /// The name a top-level `domain` line gives domain `c`.
    fn top_dom_name(&self, c: &cpl_next_ir::ty::DomId) -> Option<Sym>;
    /// Whether domain `c` is one a record's field makes fresh per value.
    fn fresh_dom(&self, c: &cpl_next_ir::ty::DomId) -> bool;
    /// Whether module `m` is reached by the program.
    fn seen(&self, m: ModId) -> bool;
}

/// `top(ModId)`: what a module's top level binds under one name, in order; the program's
/// alone binds any.
pub trait TopLevel {
    fn top_values(&self, m: ModId) -> &[crate::decls::TopValue];
}

impl TopLevel for Decls {
    fn top_values(&self, m: ModId) -> &[crate::decls::TopValue] {
        match m == self.program {
            true => &self.top_values,
            false => &[],
        }
    }
}

/// `summary(ItemId)`: what a fn's body adds to its set parameters, read without checking it.
pub trait Summaries {
    /// What `f`'s body adds to its `slot`-th set parameter, if anything.
    fn adds(&self, f: FnId, slot: usize) -> Option<SetTy>;
    /// What the top level puts in the `k`-th set of global `g`'s type.
    fn global_set(&self, g: GlobalId, k: usize) -> Option<SetTy>;
    /// The call and result slot whose sets a `SetTy::AddedAt(c)` names; none for a call in
    /// code that never runs.
    fn added_at(&self, c: cpl_next_ir::ty::AddedId) -> Option<(FnRef, usize)>;
}

/// The impl one trait's call takes at one type: its index and the type arguments its head binds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub imp: crate::decls::ImplIdx,
    pub binds: Vec<Ty>,
}

/// `impl_for(TraitId, args, Ty)`: which impl a type takes, as the checker chose it. Keyed by the trait
/// with its arguments (`Int` has `Into<Char>` and `Into<U64>`) and the type itself, compared by
/// structure, so an instance's type that no item names has its answer too.
pub trait ImplChoice {
    /// The impl of `r` that `t` takes: the head ranked first (R08.1.9), a domain's row as
    /// `ImplIdx::Row`. `None` when no impl's head fits, two do, or the chosen one's bounds fail.
    fn impl_for(&self, tr: TraitId, args: &[Ty], t: &Ty) -> Option<Chosen>;
    /// Each trait `t` implements with the impl it takes, by `TraitId`, then `ImplIdx`.
    fn impls_on(&self, t: &Ty) -> Vec<(TraitId, Chosen)>;
}

/// Methods by name, each keyed by its `Sym`: the candidates a member call picks among. It lists
/// candidates only, never fits or ranks them; which one a receiver takes is `ImplChoice`'s.
pub trait Methods {
    /// The library methods named `name`, from any std module: a method call needs no import
    /// (R11.3.4).
    fn methods_named(&self, name: Sym) -> &[FnId];
    /// The fns named `name` of impls over a shape of struct `s` (`impl Rev<[D]T>:`, R08.1.3).
    fn shaped(&self, s: StructId, name: Sym) -> &[FnId];
    /// The traits that declare a fn named `name`.
    fn traits_declaring(&self, name: Sym) -> Vec<TraitId>;
    /// The fns once, or also, called `name` (`@aka`, `@was`).
    fn renamed_from(&self, name: Sym) -> Vec<FnId>;
    /// Trait `tr`'s fns in the order it declares them (R01.8.8).
    fn trait_fns(&self, tr: TraitId) -> Vec<(Sym, FnId)>;
}

/// `item(ItemId)` and the module text a `SourceId` lies in: what a body's checker reads of the
/// source. `Loaded` serves it until the db answers `ItemOf`/`Parse` per query.
pub trait Bodies {
    /// Item `id`'s syntax, its spans counted from its start.
    fn item(&self, id: &cpl_next_base::ids::ItemId) -> Option<cpl_next_syntax::ast::Item>;
    /// The text of the module `at` lies in.
    fn source(&self, at: &cpl_next_base::ids::SourceId) -> &crate::modules::Text;
    /// The source text `at` covers.
    fn text(&self, at: &cpl_next_base::ids::SourceId) -> &str;
}

/// `generic(ItemId)`: one fn's generic IR.
pub trait Generics {
    fn generic(&self, key: &FuncKey) -> Option<&Func<Ty>>;
}

impl Items for Decls {
    fn ranges_after(&self, item: &cpl_next_base::ids::ItemId) -> Vec<&crate::decls::TopRange> {
        let after = self.ranges_after.get(item).map_or(&[][..], Vec::as_slice);
        (after.iter())
            .filter_map(|at| self.top_ranges.iter().find(|r| r.at == *at))
            .collect()
    }
    fn f(&self, id: FnId) -> &FnDecl {
        &self.fns[id]
    }
    fn top_name(&self, g: cpl_next_ir::ty::TopValueId) -> Option<Sym> {
        (self.top_values.iter()).find(|v| v.id == g).map(|v| v.name)
    }
    fn s(&self, id: StructId) -> &StructDecl {
        &self.structs[id]
    }
    fn t(&self, id: TraitId) -> &TraitDecl {
        &self.traits[id]
    }
    fn imp(&self, i: crate::decls::ImplId) -> &ImplDecl {
        &self.impls[i]
    }
    fn impl_row(&self, i: crate::decls::ImplId) -> usize {
        self.impls.row_of(i)
    }
    fn context_key(&self, id: crate::decls::ContextId) -> &cpl_next_base::ids::ItemKey {
        self.contexts.key(id)
    }
    fn context(&self, id: crate::decls::ContextId) -> &crate::decls::ContextDecl {
        &self.contexts[id]
    }
    fn dom_rows(&self, k: &cpl_next_ir::ty::DomId) -> Vec<ImplDecl> {
        if self.dom_keys.contains(k) {
            return Vec::new();
        }
        let (at, module) = self.dom_home(k);
        crate::decls::domain_rows(self, self, k.clone(), at, module)
    }
    fn impls_by_trait(&self, tr: TraitId) -> &[crate::decls::ImplId] {
        self.impls_by_trait.get(&tr).map_or(&[], Vec::as_slice)
    }
    fn ranked(&self, tr: TraitId) -> Option<&[crate::decls::ImplId]> {
        (self.impls_ranked.as_ref()).map(|r| r.get(&tr).map_or(&[][..], Vec::as_slice))
    }
    fn impls_named(&self, name: Sym) -> &[crate::decls::ImplId] {
        self.impls_by_member.get(&name).map_or(&[], Vec::as_slice)
    }
    fn live(&self, i: crate::decls::ImplId) -> bool {
        Decls::live(self, &self.impls[i])
    }
    fn fns_of(&self, item: &cpl_next_base::ids::ItemId) -> &[FnId] {
        Decls::fns_of(self, item)
    }
    fn fn_place(&self, f: FnId) -> usize {
        self.fns.row_of(f)
    }
    fn struct_place(&self, s: StructId) -> usize {
        self.structs.row_of(s)
    }
    fn trait_place(&self, t: TraitId) -> usize {
        self.traits.row_of(t)
    }
    fn context_place(&self, c: crate::decls::ContextId) -> usize {
        self.contexts.row_of(c)
    }
    fn impl_traits(&self, t: &Ty) -> Vec<TraitId> {
        let mut out: Vec<TraitId> = match t {
            Ty::Var(_) | Ty::Error => self.impls_by_trait.keys().copied().collect(),
            Ty::Struct(s, ..) => (self.impls_by_head.get(s).into_iter().flatten())
                .chain(&self.impls_unheaded)
                .copied()
                .collect(),
            _ => self.impls_unheaded.clone(),
        };
        out.sort_by_key(|&tr| self.traits.row_of(tr));
        out.dedup();
        out
    }
}

impl Signatures for Decls {
    fn sym(&self, text: &str) -> Option<crate::sym::Sym> {
        self.syms.get(text)
    }
    fn traits_with(&self, name: Sym) -> Vec<TraitId> {
        (self.traits.ids())
            .filter(|tr| self.traits[tr].methods.contains_key(&name))
            .collect()
    }
}

impl Texts for Decls {
    fn text(&self, s: Sym) -> &str {
        self.syms.text(s)
    }
}

impl TypeTables for Decls {
    fn core_type(&self, n: crate::sym::Sym) -> Option<crate::decls::CoreType> {
        self.core_types.get(&n).copied()
    }

    fn alias(&self, id: AliasId) -> &AliasDecl {
        &self.aliases[id]
    }
    fn konst(&self, id: ConstId) -> &LibConst {
        &self.consts[id]
    }
    fn top_value(
        &self,
        name: crate::sym::Sym,
    ) -> Option<(cpl_next_ir::ty::TopValueId, crate::decls::TopValue)> {
        let v = crate::decls::top_value(&self.top_values, name)?;
        Some((v.id, v.clone()))
    }
    fn operator(&self, op: crate::sym::Sym) -> Option<FnId> {
        self.operator_fn_of(op, true)
    }
    fn getter(&self, m: crate::sym::Sym) -> Option<FnId> {
        let tr = self.roles.domain?;
        (self.member(&self.traits[tr].methods, self.syms.text(m))).filter(|f| self.fns[f].getter)
    }
}

impl RoleStructs for Decls {
    fn role_struct(&self, r: Role) -> Option<StructId> {
        role_struct_of(&self.roles, &self.sugar, r)
    }
}

impl RoleRows for Decls {
    fn role_trait(&self, r: Role) -> Option<TraitId> {
        match r {
            Role::Iteration => self.roles.iteration,
            Role::Positions => self.roles.domain,
            Role::Order => self.roles.order,
            Role::Convert => self.roles.convert,
            Role::FromInt => self.roles.from_int,
            Role::Counted => self.roles.counted,
            Role::RangeBounds => self.roles.bounds,
            Role::Endpoint => self.roles.endpoint,
            Role::DeriveFields => self.roles.derive_fields,
            Role::MemoTable => self.roles.memo_table,
            Role::Random => self.roles.random,
            Role::Uniform => self.roles.uniform,
            _ => None,
        }
    }
    fn role_fn(&self, r: Role) -> Option<FnId> {
        match r {
            Role::Print => self.roles.print,
            Role::Write => self.roles.write,
            Role::Todo => self.roles.todo,
            Role::Fields => self.roles.fields,
            Role::Interpolation => self.roles.interpolate,
            Role::VariantCheck => self.roles.variant_check,
            Role::VariantTag => self.roles.variant_tag,
            Role::StrLiteral => self.sugar.str_literal,
            Role::RangeLiteral => self.sugar.range_literal,
            _ => None,
        }
    }
    fn marked(&self, f: FnId, d: Decorator) -> bool {
        Marks::marked_fns(self, d).contains(&f)
    }
    fn binary_operator(&self, op: Sym) -> Option<FnId> {
        self.operator_fn_of(op, true)
    }
    fn unary_operator(&self, op: Sym) -> Option<FnId> {
        self.operator_fn_of(op, false)
    }
    fn operator_traits(&self, op: Sym) -> Vec<TraitId> {
        self.operator_traits_of(op).collect()
    }
    fn operator_method(&self, tr: TraitId) -> Option<(Sym, FnId)> {
        self.operator_method_of(tr)
    }
    fn literal_trait(&self, op: Sym) -> Option<TraitId> {
        self.literal_trait_of(op)
    }
    fn walk(&self, tr: TraitId) -> Option<(Sym, FnId)> {
        self.walk_of(tr, false)
    }
    fn own_walk(&self, tr: TraitId) -> Option<(Sym, FnId)> {
        self.walk_of(tr, true)
    }
    fn role_member(&self, m: RoleMember) -> Option<(Sym, FnId)> {
        self.role_members.get(&m).copied()
    }
    fn is_operator_trait(&self, tr: TraitId) -> bool {
        self.operators.iter().any(|&(_, t)| t == tr)
    }
    fn operator_of(&self, tr: TraitId) -> Option<Sym> {
        (self.operators.iter()).find_map(|&(o, t)| (t == tr).then_some(o))
    }
}

impl MarkSearches for Decls {
    fn index_fns(&self, on: &Ty) -> &[FnId] {
        let own = match on {
            Ty::Struct(s, ..) => self.marks_by.index_on.get(s),
            _ => None,
        };
        own.map_or(self.marks_by.index_any.as_slice(), Vec::as_slice)
    }
    fn index_key(&self, params: usize) -> Option<StructId> {
        self.marks_by.index_keys.get(&params).copied()
    }
    fn index_view(&self, s: StructId) -> bool {
        self.marks_by.index_views.contains(&s)
    }
    fn coercion(&self, from: StructId, to: StructId) -> Option<FnId> {
        self.marks_by.coercions.get(&(from, to)).copied()
    }
    fn marked_from_op(&self, s: StructId) -> &[FnId] {
        self.marks_by.from_op.get(&s).map_or(&[][..], Vec::as_slice)
    }
    fn traces(&self, f: FnId) -> bool {
        self.marks_by.trace.contains(&f)
    }
    fn pattern_of(&self, s: StructId) -> Option<FnId> {
        self.marks_by.pattern_of.get(&s).copied()
    }
}

impl Marks for Decls {
    fn role_fns(&self, r: Role) -> &[FnId] {
        match r {
            Role::Trace => &self.roles.trace,
            _ => &[],
        }
    }
    fn marked_fns(&self, d: Decorator) -> &[FnId] {
        match d {
            Decorator::Input => &self.input_fns,
            Decorator::Index => &self.index_fns,
            Decorator::Pattern => &self.pattern_fns,
            Decorator::FromOp => &self.from_op,
            Decorator::Coerce => &self.coercions,
            _ => &[],
        }
    }
}

impl Shapes for Decls {
    fn n_sets(&self, s: StructId) -> usize {
        self.struct_sets.get(&s).copied().unwrap_or(0)
    }
    fn value_params(&self, s: StructId) -> &[usize] {
        &self.structs[s].value_params
    }
    fn struct_defaults(&self, s: StructId) -> Option<&Vec<Option<Ty>>> {
        self.struct_defaults.get(&s)
    }
    fn owned_params(&self, s: StructId) -> Vec<(usize, &str, Ty)> {
        crate::decls::owned_params(&self.structs[s])
    }
    fn by_arity(&self, s: StructId, n: usize) -> StructId {
        crate::decls::by_arity(&self.struct_arity, s, n)
    }
    fn tuple(&self, n: usize) -> Option<StructId> {
        self.tuples.get(&n).copied()
    }
    fn record(&self, fields: &[Sym]) -> Option<StructId> {
        crate::decls::record_of(&self.records, &self.syms, fields)
    }
    fn record_fields(&self, s: StructId) -> Option<Vec<Sym>> {
        crate::decls::fields_of_record(&self.records, &self.syms, s)
    }
    fn field_names(&self, s: StructId) -> Vec<Sym> {
        self.structs[s].fields.iter().map(|(f, _)| *f).collect()
    }
    fn member(&self, m: Sym) -> Option<StructId> {
        self.member_types.get(&m).copied()
    }
    fn variant(&self, e: StructId, name: Sym) -> Option<usize> {
        (self.structs[e].variants.iter()).position(|(v, _)| *v == name)
    }
}

impl FnFacts for Decls {
    fn writes_cache(&self, f: FnId) -> bool {
        self.writes_cache(f)
    }
    fn overloads(&self, first: FnId) -> &[FnId] {
        self.overloads.get(&first).map_or(&[], Vec::as_slice)
    }
    fn domain_params(&self, f: FnId) -> &[usize] {
        self.domain_params.get(&f).map_or(&[], Vec::as_slice)
    }
    fn value_params(&self, f: FnId) -> &[usize] {
        &self.fns[f].value_params
    }
    fn ordered_params(&self, f: FnId) -> &[usize] {
        self.ordered_params.get(&f).map_or(&[], Vec::as_slice)
    }
    fn memo_clear(&self, f: FnId) -> Option<FnId> {
        self.memo_clears.get(&f).copied()
    }
    fn ret_hole(&self, f: FnId) -> bool {
        self.ret_holes.contains(&f)
    }
    fn refused(&self, f: FnId) -> bool {
        self.refused_fns.contains(&f)
    }
    fn body_rejected(&self, f: FnId) -> bool {
        self.rejected_bodies.contains(&f)
    }
    fn arg_may_be_domain(&self, tr: TraitId, j: usize) -> bool {
        self.arg_may_be_domain(tr, j)
    }
}

impl DomFacts for Decls {
    fn top_dom(&self, name: Sym) -> Option<&Ty> {
        self.top_doms.get(&name)
    }
    fn top_dom_name(&self, c: &cpl_next_ir::ty::DomId) -> Option<Sym> {
        self.top_dom_names.get(c).copied()
    }
    fn fresh_dom(&self, c: &cpl_next_ir::ty::DomId) -> bool {
        self.fresh_doms.iter().any(|f| f.0 == *c)
    }
    fn seen(&self, m: ModId) -> bool {
        self.seen(m)
    }
}

impl Names for Decls {
    fn named(&self, m: ModId, name: Sym) -> Option<Named> {
        self.views[m.0].get(&name).copied()
    }
    fn export(&self, m: ModId, name: Sym) -> Option<(Named, bool)> {
        self.exports[m.0].get(&name).copied()
    }
    fn is_ambiguous(&self, m: ModId, name: Sym) -> bool {
        self.ambiguous[m.0].contains(&name)
    }
    fn free_form(&self, m: ModId, name: Sym) -> Option<(TraitId, Sym)> {
        Decls::free_form(self, m, name)
    }
    fn top_value(&self, m: ModId, name: Sym) -> Option<cpl_next_ir::ty::TopValueId> {
        (m == self.program)
            .then(|| crate::decls::top_value(&self.top_values, name).map(|v| v.id))
            .flatten()
    }
    fn names(&self, m: ModId) -> Vec<(Sym, Named)> {
        self.views[m.0].iter().map(|(n, x)| (*n, *x)).collect()
    }
    fn exporters(&self, name: Sym) -> Vec<ModId> {
        (0..self.module_names.len())
            .filter(|&i| Some(ModId(i)) != self.core && self.of_std[i])
            .filter(|&i| self.exports[i].get(&name).is_some_and(|e| e.1))
            .map(ModId)
            .collect()
    }
    fn module_name(&self, m: ModId) -> &str {
        &self.module_names[m.0]
    }
    fn of_program(&self, m: ModId) -> bool {
        Decls::of_program(self, m)
    }
    fn statements(&self, m: ModId) -> &[cpl_next_base::ids::ItemId] {
        match m == self.program {
            true => &self.statements,
            false => &[],
        }
    }
}

impl Bodies for crate::modules::Loaded {
    fn item(&self, id: &cpl_next_base::ids::ItemId) -> Option<cpl_next_syntax::ast::Item> {
        (self.modules.iter())
            .filter(|m| m.name == *id.module)
            .flat_map(|m| m.items.iter())
            .find(|i| i.id == *id)
            .map(|i| i.item.clone())
    }
    fn source(&self, at: &cpl_next_base::ids::SourceId) -> &crate::modules::Text {
        self.text_of(at)
    }
    fn text(&self, at: &cpl_next_base::ids::SourceId) -> &str {
        self.text(at)
    }
}

impl Methods for Decls {
    fn methods_named(&self, name: Sym) -> &[FnId] {
        self.methods.get(&name).map_or(&[], Vec::as_slice)
    }
    fn shaped(&self, s: StructId, name: Sym) -> &[FnId] {
        self.structs[s].shaped.get(&name).map_or(&[], Vec::as_slice)
    }
    fn traits_declaring(&self, name: Sym) -> Vec<TraitId> {
        Signatures::traits_with(self, name)
    }
    fn renamed_from(&self, name: Sym) -> Vec<FnId> {
        let name = self.syms.text(name);
        let named = |f: &FnDecl| f.aka.iter().chain(&f.was).any(|n| n == name);
        (self.fns.ids()).filter(|f| named(&self.fns[f])).collect()
    }
    fn trait_fns(&self, tr: TraitId) -> Vec<(Sym, FnId)> {
        self.trait_fns(tr)
    }
}

impl Summaries for SetAdds {
    fn adds(&self, f: FnId, slot: usize) -> Option<SetTy> {
        self.params.get(&(f, slot)).cloned()
    }
    fn global_set(&self, g: GlobalId, k: usize) -> Option<SetTy> {
        self.globals.get(&(g.0, k)).cloned()
    }
    fn added_at(&self, c: cpl_next_ir::ty::AddedId) -> Option<(FnRef, usize)> {
        self.calls.get(&c).cloned()
    }
}

impl Generics for HashMap<FuncKey, Func<Ty>> {
    fn generic(&self, key: &FuncKey) -> Option<&Func<Ty>> {
        self.get(key)
    }
}

#[cfg(test)]
mod tests;

/// Ids ordered through a reader of the declarations' places.
macro_rules! keys_of {
    ($($view:ident),*) => {$(
        impl cpl_next_ir::order::Keys for dyn $view + '_ {
            fn fn_place(&self, f: FnId) -> usize {
                Items::fn_place(self, f)
            }
            fn struct_place(&self, s: StructId) -> usize {
                Items::struct_place(self, s)
            }
            fn trait_place(&self, t: TraitId) -> usize {
                Items::trait_place(self, t)
            }
        }
    )*};
}
keys_of!(Items, Signatures);

/// The parameters a call to `f` lends to its result, receiver first, from its signature: the
/// heap ones it declares `lends` (R05.6.1), else each whose type is a type parameter the result
/// type holds, and, for a result whose type is a type parameter, each that holds it: the result
/// may be a cell of it (R05.5.3).
pub fn lends(d: &dyn Signatures, f: FnId) -> std::collections::BTreeSet<usize> {
    use crate::decls::SelfMode;
    use cpl_next_ir::ty::params_in;
    let fd = d.f(f);
    let mut held = std::collections::BTreeSet::new();
    params_in(&fd.ret, &mut held);
    let recv = (fd.self_mode != SelfMode::None).then_some(fd.self_ty.as_ref());
    let tys: Vec<&Ty> = (recv.flatten().into_iter())
        .chain(fd.params.iter().map(|p| &p.ty))
        .collect();
    (tys.iter().enumerate())
        .filter(|(i, t)| match &fd.lends {
            Some(ls) => ls.contains(i) && !t.copied(&crate::fields::fields(d)),
            None => match (t, &fd.ret) {
                (Ty::Param(k), _) => held.contains(k),
                (_, Ty::Param(k)) => {
                    let mut ps = std::collections::BTreeSet::new();
                    params_in(t, &mut ps);
                    ps.contains(k)
                }
                _ => false,
            },
        })
        .map(|(i, _)| i)
        .collect()
}
