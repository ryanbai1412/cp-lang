//! Check libart.corrupt: hostile or damaged bytes load nothing and never panic.
mod toy;

use cpl_persist::{open, Bad, Want, HEADER_LEN};
use std::sync::Arc;
use toy::{one_section, seal, Item, WANT_HEAD};

fn toy_bytes() -> Vec<u8> {
    toy::write(&[0, 1, 2]).bytes
}

/// Opens `bytes` and decodes both toy sections, as the loader would.
fn load(bytes: &[u8]) -> Result<(), Bad> {
    let artifact = open(bytes, &WANT_HEAD, toy::fnv)?;
    artifact.section::<Arc<str>, Item>("toy.items")?;
    artifact.section::<Arc<str>, usize>("toy.lens")?;
    Ok(())
}

/// What decoding section `t` of the sealed `payload` as `(u8, V)` entries says.
fn section<V: cpl_persist::Decode>(payload: &[u8]) -> Result<(), Bad> {
    let bytes = seal(payload);
    open(&bytes, &WANT_HEAD, toy::fnv)?.section::<u8, V>("t")?;
    Ok(())
}

fn malformed(what: &str, got: Result<(), Bad>) {
    match got {
        Err(Bad::Malformed { what: w, .. }) if w == what => {}
        other => panic!("want Malformed({what}), got {other:?}"),
    }
}

#[test]
fn empty_and_short_bytes_are_rejected() {
    assert_eq!(load(&[]), Err(Bad::Short));
    assert_eq!(load(&toy_bytes()[..HEADER_LEN + 7]), Err(Bad::Short));
    assert_eq!(
        load(b"ELF\0 and then some bytes to pass the length check"),
        Err(Bad::Magic)
    );
}

#[test]
fn every_truncation_is_rejected() {
    let bytes = toy_bytes();
    assert_eq!(load(&bytes), Ok(()));
    for len in 0..bytes.len() {
        assert!(load(&bytes[..len]).is_err(), "prefix of {len} bytes loaded");
    }
}

#[test]
fn every_bit_flip_is_rejected() {
    let bytes = toy_bytes();
    for bit in 0..bytes.len() * 8 {
        let mut flipped = bytes.clone();
        flipped[bit / 8] ^= 1 << (bit % 8);
        assert!(load(&flipped).is_err(), "bit {bit} flipped loaded");
    }
}

#[test]
fn resealed_bit_flips_never_panic() {
    let bytes = toy_bytes();
    let payload = &bytes[HEADER_LEN..bytes.len() - 8];
    for bit in 0..payload.len() * 8 {
        let mut flipped = payload.to_vec();
        flipped[bit / 8] ^= 1 << (bit % 8);
        let _ = load(&seal(&flipped));
    }
}

#[test]
fn wrong_key_or_text_loads_nothing() {
    let bytes = toy_bytes();
    let wrong = |want: Want| open(&bytes, &want, toy::fnv).map(|_| ());
    let key = Some(1);
    assert_eq!(
        wrong(Want { key, ..WANT_HEAD }),
        Err(Bad::Key {
            found: toy::HEAD.key
        })
    );
    let found = toy::HEAD.lib_text_hash;
    assert_eq!(
        wrong(Want {
            lib_text_hash: 2,
            ..WANT_HEAD
        }),
        Err(Bad::TextHash { found })
    );
    let derived = open(
        &bytes,
        &Want {
            key: None,
            ..WANT_HEAD
        },
        toy::fnv,
    )
    .expect("opens");
    assert_eq!(derived.head(), toy::HEAD);
    assert_eq!(
        open(&bytes, &WANT_HEAD, |_| 0).map(|_| ()),
        Err(Bad::Checksum)
    );
}

#[test]
fn huge_lengths_are_rejected_before_allocating() {
    let mut bytes = toy_bytes();
    let actual = (bytes.len() - HEADER_LEN - 8) as u64;
    bytes[20..28].copy_from_slice(&u64::MAX.to_le_bytes());
    assert_eq!(
        load(&bytes),
        Err(Bad::Length {
            payload_len: u64::MAX,
            actual
        })
    );
    let small = Want {
        budget: actual / 4,
        ..WANT_HEAD
    };
    let budget = small.budget;
    let got = open(&toy_bytes(), &small, toy::fnv).map(|_| ());
    assert_eq!(
        got,
        Err(Bad::OverBudget {
            payload_len: actual,
            budget
        })
    );

    let max = [0xff, 0xff, 0xff, 0xff, 0x0f];
    malformed(
        "length past the end",
        load(&seal(&[&max[..], b"abc"].concat())),
    );
    malformed(
        "usize over u32",
        load(&seal(&[0xff, 0xff, 0xff, 0xff, 0x1f])),
    );
    malformed(
        "length past the end",
        section::<Vec<u64>>(&one_section(&[], &[1, 0, 0xfe, 0x7f])),
    );
    malformed(
        "length past the end",
        section::<String>(&one_section(&[], &[1, 0, 0x40, b'x'])),
    );
    malformed(
        "length past the end",
        load(&seal(&[0, 1, 1, b't', 0x7f, 0])),
    );
}

#[test]
fn deep_nesting_is_rejected() {
    #[derive(Debug)]
    struct Tree {
        _kids: Vec<Tree>,
    }
    cpl_persist::persist!(Tree { _kids });
    let mut body = vec![1, 0];
    body.extend([1; 1000]);
    body.push(0);
    let len = body.len() as u16;
    let mut payload = vec![0, 1, 1, b't', len as u8 | 0x80, (len >> 7) as u8];
    payload.extend(body);
    malformed("nested past MAX_DEPTH", section::<Tree>(&payload));
}

#[test]
fn malformed_values_are_rejected() {
    let at = |body: &[u8]| one_section(&["s"], &[&[1, 0][..], body].concat());
    malformed(
        "varint not in shortest form",
        section::<u64>(&at(&[0x80, 0])),
    );
    malformed("varint over 64 bits", section::<u64>(&at(&[0xff; 10])));
    malformed("bool not 0 or 1", section::<bool>(&at(&[2])));
    malformed("option tag not 0 or 1", section::<Option<u8>>(&at(&[2])));
    malformed(
        "char not a scalar value",
        section::<char>(&at(&[0x80, 0xb0, 0x03])),
    );
    malformed("u16 out of range", section::<u16>(&at(&[0x80, 0x80, 0x04])));
    malformed("string not UTF-8", section::<String>(&at(&[1, 0xff])));
    malformed(
        "string number past the table",
        section::<Arc<str>>(&at(&[1])),
    );
    malformed(
        "map keys not strictly ascending",
        section::<std::collections::BTreeMap<u8, u8>>(&at(&[2, 5, 0, 5, 0])),
    );
    malformed("trailing bytes", section::<u8>(&at(&[0, 0])));
    malformed("truncated", section::<(u8, u8)>(&at(&[0])));
    malformed(
        "section names not strictly ascending",
        load(&seal(&[0, 2, 1, b't', 0, 1, b't', 0])),
    );
    malformed("trailing bytes", load(&seal(&[0, 0, 9])));
}
