//! How a declaration row is written to a library artifact (items.md A3; std-artifact.md
//! section 7): every row type and what it holds, field by field, beside one another.
use super::forms::UseForm;
use super::{
    Absent, DecoratorWord, FnFacts, LayerFacts, LibAnswers, LibFacts, ModuleAnswer, Roles,
    RowOrder, StructFacts, Sugar, TraitFacts, UseWord,
};
use super::{
    AliasDecl, AliasId, Body, ConstId, ContextDecl, ContextId, CoreType, CtxField, FieldBound,
    FnDecl, ImplDecl, LibConst, ModId, Named, Owner, Param, SelfMode, Shape, Signature, StructDecl,
    TopRange, TopValue, TraitDecl, TraitRef, TypeName, Unimplemented,
};
use crate::synth::SynthBody;
use cpl_persist::persist;

persist!(UseForm {
    public,
    path,
    names,
    glob,
    alias,
    cut,
});

persist!(ModId(n));
persist!(ConstId(n));
persist!(ContextId(n));
persist!(AliasId(n));
persist!(
    enum SelfMode {
        None,
        Value,
        Mut,
    }
);
persist!(
    enum Body {
        Written,
        Value,
        Synth(a),
        None,
        Extern,
    }
);
persist!(
    enum CoreType {
        Prim(a),
        Raw,
    }
);
persist!(
    enum Owner {
        Struct(a),
        Trait(a),
        Impl(a),
    }
);
persist!(
    enum Named {
        Fn(a),
        Struct(a),
        Trait(a),
        Alias(a),
        Refused(a),
        Const(a),
        Context(a),
        Module(a),
    }
);
persist!(
    enum TypeName {
        Struct(a),
        Domain(a),
        Made(a),
        Body(a),
        Alias(a),
        Core(a),
        Field(a, b),
        Const(a),
        Top(a),
        Generic(a),
    }
);
persist!(TraitRef { tr, args });
persist!(Unimplemented { code, help, fix });
persist!(Shape { of, twins });
persist!(FieldBound {
    param,
    tr,
    walk,
    at
});
persist!(Param {
    name,
    label,
    ty,
    mutable,
    owned,
    named_only,
    variadic,
    default,
    written,
    opt_mut,
});
persist!(FnDecl {
    name,
    type_names,
    owner,
    self_mode,
    self_owned,
    self_name,
    self_ty,
    generics,
    owner_generics,
    value_params,
    bounds,
    field_bounds,
    implied,
    params,
    labels,
    ret,
    n_sets,
    n_ret_sets,
    region,
    lends,
    body,
    intrinsic,
    fast,
    getter,
    droppable,
    public,
    uses,
    same_keys,
    aka,
    aka_args,
    was,
    on_destructure,
    item,
    span,
    module,
    made,
    holes_from,
    at,
    shape,
});
persist!(StructDecl {
    local_name,
    name,
    word,
    record,
    generics,
    value_params,
    fields,
    var_fields,
    pub_fields,
    cached,
    spelled,
    field_at,
    type_names,
    defaults,
    module,
    item,
    n_sets,
    laws,
    methods,
    consts,
    shaped,
    ctor,
    variants,
    values,
    bounds,
    owned,
    broken,
});
persist!(TraitDecl {
    public,
    name,
    module,
    alias,
    supers,
    wheres,
    laws,
    methods,
    defaults,
    assoc,
    assoc_bounds,
    unimplemented,
    row,
    derived,
    plain,
    copies_fns,
    self_defaults,
});
persist!(TopValue {
    id,
    name,
    item,
    mutable,
    within,
    spelled
});
persist!(LibConst {
    module,
    name,
    item,
    ty,
    init
});
persist!(AliasDecl {
    name,
    module,
    at,
    generics,
    ty,
    names,
    program
});
persist!(TopRange {
    at,
    range,
    reads,
    axis
});
persist!(ImplDecl {
    trait_,
    generics,
    bounds,
    field_bounds,
    for_,
    methods,
    at,
    assoc_at,
    module,
    derived,
    replaced,
});
persist!(ContextDecl {
    item,
    module,
    name,
    fields
});
persist!(CtxField { name, ty, default });
persist!(
    enum SynthBody {
        EqFields(a),
        LtFields(a),
        EachField { method, fields },
        MadeEach { method, fields },
        MadeStatic { method, fields },
        PackFields { method, fields },
        VariantEach { method, variants },
        VariantCmp { lt, variants },
        VariantPack { method, variants },
        VariantByTag { method, variants },
        VariantName { method, variants },
        Getter(a),
        SelfValue,
        Without { added, kept },
        ProductCount { count, n },
        ProductNth { nth, count, fields },
        ProductOrd { ord, count, fields },
        EnumToInt(a),
        IntToEnum { check, variants },
        EnumCount(a),
        Laws { laws, keys, of },
        WithDefaults(a),
    }
);
persist!(Signature {
    fns,
    structs,
    traits,
    impls,
    consts,
    contexts,
    aliases,
    misdeclared,
    type_names,
    use_names,
    decorator_names,
});
use super::Tool;
persist!(
    enum Tool {
        Test,
        Interactor,
        Check,
        Gen,
        Alt,
    }
);
persist!(FnFacts {
    rejected_body,
    refused,
    domain_params,
    ordered_params,
    coercion,
    view,
    from_op,
    ops,
    pattern,
    input,
    tools,
    index,
    fresh_slots,
    ret_hole,
    memo_clear,
    free_form,
    method,
    errors,
    roles,
    overloads,
    place_pair,
});
persist!(StructFacts {
    sets,
    defaults,
    arity,
    errors
});
persist!(TraitFacts {
    absent,
    errors,
    roles,
    operators,
    literals,
});
persist!(Absent { never, of });
persist!(ModuleAnswer {
    name,
    within,
    view,
    ambiguous,
    exports,
    errors,
    overloads,
    place_pairs,
    program,
    statements,
});
persist!(
    enum UseWord {
        Root(a),
        Named(a),
    }
);

/// A decorator word as written: a decorator by its name, so the table of them may reorder.
enum WrittenWord {
    Decorator(String),
    Table(super::StructId),
}

persist!(
    enum WrittenWord {
        Decorator(a),
        Table(a),
    }
);

cpl_persist::__if_encode! {
    impl cpl_persist::Encode for DecoratorWord {
        fn encode(&self, cx: &mut cpl_persist::EncodeCx) {
            let w = match self {
                DecoratorWord::Decorator(x) => WrittenWord::Decorator(x.name().to_string()),
                DecoratorWord::Table(s) => WrittenWord::Table(*s),
            };
            w.encode(cx);
        }
    }
}

impl cpl_persist::Decode for DecoratorWord {
    fn decode(cx: &mut cpl_persist::DecodeCx<'_>) -> Result<Self, cpl_persist::Bad> {
        match WrittenWord::decode(cx)? {
            WrittenWord::Decorator(n) => match crate::attrs::Decorator::of(&n) {
                Some(x) => Ok(DecoratorWord::Decorator(x)),
                None => Err(cx.bad("a decorator this build lacks")),
            },
            WrittenWord::Table(s) => Ok(DecoratorWord::Table(s)),
        }
    }
}
persist!(LibFacts {
    salt,
    core,
    of_std,
    seen,
    roles,
    sugar,
    operators,
    operator_methods,
    literals,
    record_home,
    claims,
    refused,
    enum_rows,
    unseen_records,
    memo_homes,
    top_doms,
    top_types,
    top_ranges,
    ranges_after,
    top_values,
    fresh_doms,
    dom_keys,
    dom_rows_made,
    dom_random,
    dom_seen,
    dom_made,
    errors,
    names,
    order,
});

persist!(LibAnswers {
    items,
    modules,
    syntax,
    facts,
    layer,
});

persist!(LayerFacts {
    own,
    public,
    shapes,
    rows,
    forms,
    writers,
    variadics,
    core_first,
    core_uses,
    rule_items,
    rule_syntax,
});
persist!(RowOrder {
    fns,
    structs,
    traits,
    impls,
    consts,
    contexts,
    aliases,
});
persist!(Roles {
    option,
    print,
    write,
    trace,
    iteration,
    recipe,
    comprehension,
    entry,
    cut,
    domain,
    order,
    convert,
    batch_source,
    reads_as,
    from_int,
    counted,
    bounds,
    endpoint,
    interpolate,
    pack,
    interactor,
    derive_fields,
    derive_parts,
    derive_named,
    variant_check,
    variant_tag,
    token_input,
    collect,
    walk_equal,
    write_slice,
    row_views,
    column_views,
    project_row,
    project_column,
    todo,
    debug,
    debug_all,
    alphabet,
    law_sample,
    fail,
    key_prefix,
    key_suffix,
    skip_prefix,
    skip_suffix,
    fields,
    memo_table,
    random,
    uniform,
    lawful,
    views,
    indexed,
    plain,
    clone,
    finite,
});
persist!(Sugar {
    list,
    str,
    map,
    array,
    str_literal,
    range_literal,
    bounds_literal,
});
