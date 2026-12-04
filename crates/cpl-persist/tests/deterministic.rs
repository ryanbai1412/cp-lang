//! Check libart.deterministic: the toy section's bytes depend only on its entries.
mod toy;

#[test]
fn insertion_order_does_not_change_bytes() {
    let orders = [[0, 1, 2], [2, 1, 0], [1, 0, 2], [1, 2, 0]];
    let first = toy::write(&orders[0]);
    for order in &orders[1..] {
        assert_eq!(toy::write(order), first, "order {order:?}");
    }
}

#[test]
fn toy_payload_is_pinned() {
    let got = toy::write(&[0, 1, 2]);
    assert_eq!(got.payload(), toy::WANT, "payload {:?}", got.payload());
}
