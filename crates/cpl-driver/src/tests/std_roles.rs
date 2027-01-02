/// `lo..hi` reads its struct off the ends' `@role(endpoint)` impl, so std fills the role with
/// a trait of one associated type and implements it for every domain (decision 456).
#[test]
fn std_fills_the_endpoint_role_and_every_domain_has_it() {
    let std = crate::tests::warm()
        .get::<crate::front::StdDecls>(&())
        .unwrap();
    let d = &std.0.d;
    let tr = d.roles.endpoint.expect("std fills `@role(endpoint)`");
    assert_eq!(d.traits[tr].assoc.len(), 1);
    assert!(d.trait_impls(tr).count() >= 1);
}

/// `roles(std)` folded from item signatures names the fn std's declarations give each fn role,
/// `bounds_literal` (decision 812) among them.
#[test]
fn std_roles_answer_each_fn_role_as_collected() {
    use crate::front::answers::RolesOf;
    use crate::front::queries::Scope;
    use cpl_items::views::{RoleRows, RoleStructs};
    use cpl_ty::roles::Role;
    let db = crate::tests::warm();
    let std = db.get::<crate::front::StdDecls>(&()).unwrap();
    let got = db.get::<RolesOf>(&Scope::Std).unwrap().0;
    let view = crate::db_items::DbItems::new(&db, &Scope::Std);
    for r in Role::ALL {
        assert_eq!(view.role_fn(r), std.0.d.role_fn(r), "{}", r.name());
        assert_eq!(view.role_trait(r), std.0.d.role_trait(r), "{}", r.name());
        assert_eq!(view.role_struct(r), std.0.d.role_struct(r), "{}", r.name());
        assert_eq!(got.role_fn(r), std.0.d.role_fn(r), "{}", r.name());
    }
    for &(op, tr) in &got.operators {
        assert_eq!(view.operator_of(tr), std.0.d.operator_of(tr));
        assert_eq!(
            view.operator_traits(op),
            RoleRows::operator_traits(&std.0.d, op)
        );
        assert_eq!(view.binary_operator(op), std.0.d.binary_operator(op));
        assert_eq!(view.unary_operator(op), std.0.d.unary_operator(op));
    }
    assert!(got.role_fn(Role::BoundsLiteral).is_some());
}
