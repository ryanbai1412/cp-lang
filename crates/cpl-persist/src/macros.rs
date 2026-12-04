//! `persist!`: `Encode`/`Decode` for a struct or enum, written beside its definition.

/// Implements `Encode` and `Decode` for a struct or enum by naming each field (or each
/// variant's fields) in order. The implementations destructure without `..`, so a field added to
/// the definition but not here fails to compile:
///
/// ```
/// use std::sync::Arc;
/// struct Item { name: Arc<str>, arity: u32 }
/// cpl_persist::persist!(Item { name, arity });
/// struct Pair<T>(T, T);
/// cpl_persist::persist!(Pair<T>(a, b));
/// enum Shape { Unit, Tuple(u8, bool), Named { at: u32 } }
/// cpl_persist::persist!(enum Shape { Unit, Tuple(x, y), Named { at } });
/// ```
///
/// ```compile_fail
/// struct Item { name: std::sync::Arc<str>, arity: u32 }
/// cpl_persist::persist!(Item { name });
/// ```
///
/// An enum writes its variant's index as a `u32`, then the fields; a struct, its fields.
/// Only type parameters are supported; each must itself be `Encode`/`Decode`.
#[macro_export]
macro_rules! persist {
    (enum $name:ident $(<$($g:ident),+>)? {
        $($v:ident $(($($t:ident),* $(,)?))? $({$($f:ident),* $(,)?})?),* $(,)?
    }) => {
        $crate::__if_encode! {
            impl $(<$($g: $crate::Encode),+>)? $crate::Encode for $name $(<$($g),+>)? {
                fn encode(&self, cx: &mut $crate::EncodeCx) {
                    #[allow(non_camel_case_types, dead_code, clippy::enum_variant_names)]
                    enum Variant { $($v),* }
                    match self {
                        $(Self::$v $(($($t),*))? $({$($f),*})? => {
                            cx.variant(Variant::$v as u32);
                            $($($crate::Encode::encode($t, cx);)*)?
                            $($($crate::Encode::encode($f, cx);)*)?
                        })*
                    }
                }
            }
        }
        impl $(<$($g: $crate::Decode),+>)? $crate::Decode for $name $(<$($g),+>)? {
            fn decode(cx: &mut $crate::DecodeCx<'_>) -> ::core::result::Result<Self, $crate::Bad> {
                #[allow(non_camel_case_types, dead_code, clippy::enum_variant_names)]
                enum Variant { $($v),* }
                let index = cx.variant()?;
                $(if index == Variant::$v as u32 {
                    return Ok(Self::$v
                        $(($($crate::__field!($t, cx)),*))?
                        $({$($f: $crate::Decode::decode(cx)?),*})?);
                })*
                Err(cx.bad("variant index past the enum"))
            }
        }
    };
    ($name:ident $(<$($g:ident),+>)? ($($t:ident),* $(,)?)) => {
        $crate::__if_encode! {
            impl $(<$($g: $crate::Encode),+>)? $crate::Encode for $name $(<$($g),+>)? {
                fn encode(&self, cx: &mut $crate::EncodeCx) {
                    let Self($($t),*) = self;
                    $($crate::Encode::encode($t, cx);)*
                }
            }
        }
        impl $(<$($g: $crate::Decode),+>)? $crate::Decode for $name $(<$($g),+>)? {
            fn decode(cx: &mut $crate::DecodeCx<'_>) -> ::core::result::Result<Self, $crate::Bad> {
                Ok(Self($($crate::__field!($t, cx)),*))
            }
        }
    };
    ($name:ident $(<$($g:ident),+>)? $({$($f:ident),* $(,)?})?) => {
        $crate::__if_encode! {
            impl $(<$($g: $crate::Encode),+>)? $crate::Encode for $name $(<$($g),+>)? {
                fn encode(&self, cx: &mut $crate::EncodeCx) {
                    let Self $({$($f),*})? = self;
                    $($($crate::Encode::encode($f, cx);)*)?
                }
            }
        }
        impl $(<$($g: $crate::Decode),+>)? $crate::Decode for $name $(<$($g),+>)? {
            fn decode(cx: &mut $crate::DecodeCx<'_>) -> ::core::result::Result<Self, $crate::Bad> {
                Ok(Self $({$($f: $crate::Decode::decode(cx)?),*})?)
            }
        }
    };
}

/// One field's decode, named by its binding only so the repetition has something to repeat.
#[doc(hidden)]
#[macro_export]
macro_rules! __field {
    ($t:ident, $cx:ident) => {
        $crate::Decode::decode($cx)?
    };
}

/// Its input where `Encode` exists (natively, or wasm32 with `--cfg cpl_export`), else nothing;
/// the cfg is read here, so a crate using `persist!` declares no cfg of its own.
#[doc(hidden)]
#[cfg(any(not(target_arch = "wasm32"), cpl_export))]
#[macro_export]
macro_rules! __if_encode {
    ($($item:item)*) => {
        $($item)*
    };
}

#[doc(hidden)]
#[cfg(not(any(not(target_arch = "wasm32"), cpl_export)))]
#[macro_export]
macro_rules! __if_encode {
    ($($item:item)*) => {};
}
