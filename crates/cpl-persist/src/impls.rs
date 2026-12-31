//! `Encode`/`Decode` for the std types persisted values are made of. Floats and hash maps
//! have none: a float's bits and a hash map's order are not stable answers (§5).
use crate::{Bad, Decode, DecodeCx};
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
use crate::{Encode, EncodeCx};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// The heap an `Arc` allocation holds besides its value: the two reference counts.
pub(crate) const ARC_HEADER: u64 = 2 * size_of::<usize>() as u64;

/// The most bytes a decoder reserves ahead of the elements it has actually read.
pub(crate) const PREALLOC: usize = 1 << 16;

pub(crate) fn bytes_of<T>(n: usize) -> u64 {
    n as u64 * size_of::<T>() as u64
}

macro_rules! unsigned {
    ($($t:ty),*) => {$(
        crate::__if_encode! {
            impl Encode for $t {
                fn encode(&self, cx: &mut EncodeCx) {
                    cx.u64(u64::from(*self));
                }
            }
        }
        impl Decode for $t {
            fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
                let v = cx.u64()?;
                <$t>::try_from(v).map_err(|_| cx.bad(concat!(stringify!($t), " out of range")))
            }
        }
    )*};
}
unsigned!(u16, u32, u64);

macro_rules! signed {
    ($($t:ty),*) => {$(
        crate::__if_encode! {
            impl Encode for $t {
                fn encode(&self, cx: &mut EncodeCx) {
                    let v = i64::from(*self);
                    cx.u64(((v << 1) ^ (v >> 63)) as u64);
                }
            }
        }
        impl Decode for $t {
            fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
                let u = cx.u64()?;
                let v = (u >> 1) as i64 ^ -((u & 1) as i64);
                <$t>::try_from(v).map_err(|_| cx.bad(concat!(stringify!($t), " out of range")))
            }
        }
    )*};
}
signed!(i16, i32, i64);

crate::__if_encode! {
    impl Encode for u8 {
        fn encode(&self, cx: &mut EncodeCx) {
            cx.byte(*self);
        }
    }

    impl Encode for i8 {
        fn encode(&self, cx: &mut EncodeCx) {
            cx.byte(*self as u8);
        }
    }

    impl Encode for usize {
        fn encode(&self, cx: &mut EncodeCx) {
            cx.usize(*self);
        }
    }

    impl Encode for bool {
        fn encode(&self, cx: &mut EncodeCx) {
            cx.byte(u8::from(*self));
        }
    }

    impl Encode for char {
        fn encode(&self, cx: &mut EncodeCx) {
            cx.u64(u64::from(*self));
        }
    }

    impl Encode for () {
        fn encode(&self, _: &mut EncodeCx) {}
    }

    impl Encode for String {
        fn encode(&self, cx: &mut EncodeCx) {
            cx.str(self);
            cx.heap(self.len() as u64);
        }
    }

    impl Encode for Arc<str> {
        fn encode(&self, cx: &mut EncodeCx) {
            cx.shared_str(self);
        }
    }

    impl<T: Encode> Encode for Box<T> {
        fn encode(&self, cx: &mut EncodeCx) {
            cx.nested(|cx| (**self).encode(cx));
            cx.heap(bytes_of::<T>(1));
        }
    }

    impl<T: Encode> Encode for Arc<T> {
        fn encode(&self, cx: &mut EncodeCx) {
            let bytes = ARC_HEADER + bytes_of::<T>(1);
            cx.nested(|cx| cx.shared(Arc::as_ptr(self), bytes, |cx| (**self).encode(cx)));
        }
    }

    impl<T: Encode> Encode for Option<T> {
        fn encode(&self, cx: &mut EncodeCx) {
            match self {
                None => cx.byte(0),
                Some(v) => {
                    cx.byte(1);
                    v.encode(cx);
                }
            }
        }
    }

    impl<T: Encode> Encode for Vec<T> {
        fn encode(&self, cx: &mut EncodeCx) {
            cx.sequence(self.len(), |cx| self.iter().for_each(|v| v.encode(cx)));
            cx.heap(bytes_of::<T>(self.len()));
        }
    }

    impl<K: Encode, V: Encode> Encode for BTreeMap<K, V> {
        fn encode(&self, cx: &mut EncodeCx) {
            cx.sequence(self.len(), |cx| {
                for (k, v) in self {
                    k.encode(cx);
                    v.encode(cx);
                }
            });
            cx.heap(bytes_of::<(K, V)>(self.len()));
        }
    }

    impl<T: Encode> Encode for BTreeSet<T> {
        fn encode(&self, cx: &mut EncodeCx) {
            cx.sequence(self.len(), |cx| self.iter().for_each(|v| v.encode(cx)));
            cx.heap(bytes_of::<T>(self.len()));
        }
    }
}

impl Decode for u8 {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        cx.byte()
    }
}

impl Decode for i8 {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        cx.byte().map(|b| b as i8)
    }
}

impl Decode for usize {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        cx.usize()
    }
}

impl Decode for bool {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        let b = cx.byte()?;
        if b > 1 {
            return Err(cx.bad("bool not 0 or 1"));
        }
        Ok(b == 1)
    }
}

impl Decode for char {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        let v = cx.u64()?;
        (u32::try_from(v).ok())
            .and_then(char::from_u32)
            .ok_or_else(|| cx.bad("char not a scalar value"))
    }
}

impl Decode for () {
    fn decode(_: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        Ok(())
    }
}

impl Decode for String {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        let s = cx.str()?.to_owned();
        cx.heap(s.len() as u64);
        Ok(s)
    }
}

impl Decode for Arc<str> {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        cx.shared_str()
    }
}

impl<T: Decode> Decode for Box<T> {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        let v = cx.nested(T::decode)?;
        cx.heap(bytes_of::<T>(1));
        Ok(Box::new(v))
    }
}

impl<T: Decode> Decode for Arc<T> {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        let v = cx.nested(T::decode)?;
        cx.heap(ARC_HEADER + bytes_of::<T>(1));
        Ok(Arc::new(v))
    }
}

impl<T: Decode> Decode for Option<T> {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        let tag = cx.byte()?;
        if tag > 1 {
            return Err(cx.bad("option tag not 0 or 1"));
        }
        (tag == 1).then(|| T::decode(cx)).transpose()
    }
}

impl<T: Decode> Decode for Vec<T> {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        cx.sequence(|cx, n| {
            let mut v = Vec::with_capacity(n.min(PREALLOC / size_of::<T>().max(1)));
            for _ in 0..n {
                v.push(T::decode(cx)?);
            }
            cx.heap(bytes_of::<T>(n));
            Ok(v)
        })
    }
}

impl<K: Decode + Ord, V: Decode> Decode for BTreeMap<K, V> {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        cx.sequence(|cx, n| {
            let mut map = BTreeMap::new();
            for _ in 0..n {
                let k = K::decode(cx)?;
                if map.last_key_value().is_some_and(|(last, _)| *last >= k) {
                    return Err(cx.bad("map keys not strictly ascending"));
                }
                map.insert(k, V::decode(cx)?);
            }
            cx.heap(bytes_of::<(K, V)>(n));
            Ok(map)
        })
    }
}

impl<T: Decode + Ord> Decode for BTreeSet<T> {
    fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
        cx.sequence(|cx, n| {
            let mut set = BTreeSet::new();
            for _ in 0..n {
                let v = T::decode(cx)?;
                if set.last().is_some_and(|last| *last >= v) {
                    return Err(cx.bad("set elements not strictly ascending"));
                }
                set.insert(v);
            }
            cx.heap(bytes_of::<T>(n));
            Ok(set)
        })
    }
}

macro_rules! tuple {
    ($($t:ident $v:ident),+) => {
        crate::__if_encode! {
            impl<$($t: Encode),+> Encode for ($($t,)+) {
                fn encode(&self, cx: &mut EncodeCx) {
                    let ($($v,)+) = self;
                    $($v.encode(cx);)+
                }
            }
        }
        impl<$($t: Decode),+> Decode for ($($t,)+) {
            fn decode(cx: &mut DecodeCx<'_>) -> Result<Self, Bad> {
                Ok(($($t::decode(cx)?,)+))
            }
        }
    };
}
tuple!(A a);
tuple!(A a, B b);
tuple!(A a, B b, C c);
tuple!(A a, B b, C c, D d);
tuple!(A a, B b, C c, D d, E e);
tuple!(A a, B b, C c, D d, E e, F f);
