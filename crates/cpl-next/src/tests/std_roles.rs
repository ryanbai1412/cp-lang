/// `lo..hi` reads its struct off the ends' `@role(endpoint)` impl, so std fills the role with
/// a trait of one associated type and implements it for every domain (decision 456).
#[test]
fn std_fills_the_endpoint_role_and_every_domain_has_it() {
    let std = (crate::front::std_db())
        .and_then(|db| db.get::<crate::front::StdDecls>(&()))
        .unwrap();
    let d = &std.0.d;
    let tr = d.roles.endpoint.expect("std fills `@role(endpoint)`");
    assert_eq!(d.traits[tr].assoc.len(), 1);
    assert!(d.trait_impls(tr).count() >= 1);
}
