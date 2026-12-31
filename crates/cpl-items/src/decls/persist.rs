//! How a declaration row is written to a library artifact (items.md A3; std-artifact.md
//! section 7): every row type and what it holds, field by field, beside one another.
use super::{Absent, FnFacts, ModuleAnswer, StructFacts, TraitFacts};
use super::{
    AliasDecl, AliasId, Body, ConstId, ContextDecl, ContextId, CoreType, CtxField, FieldBound,
    FnDecl, ImplDecl, LibConst, ModId, Named, Owner, Param, Reject, SelfMode, Shape, Signature,
    StructDecl, TopRange, TopValue, TraitDecl, TraitRef, TypeName, Unimplemented,
};
use crate::synth::SynthBody;
use cpl_persist::persist;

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
persist!(Reject { when, code, text });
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
    reject,
    written,
    indexed,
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
    at,
    shape,
});
persist!(StructDecl {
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
persist!(TopRange { at, range, reads });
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
});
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
    test,
    interactor,
    index,
    fresh_slots,
    ret_hole,
    memo_clear,
    free_form,
    errors,
});
persist!(StructFacts {
    sets,
    defaults,
    arity,
    errors
});
persist!(TraitFacts { absent, errors });
persist!(Absent { never, of });
persist!(ModuleAnswer {
    name,
    within,
    view,
    ambiguous,
    exports,
    errors,
});
