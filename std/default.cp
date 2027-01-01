//! `Default`: the value a `Map`'s absent key starts at under `m[k] op= v` (R07.12.9).
//!
//! start: `Default`, `Default.default`
//! example: `Int.default() == 0`

/// The value `T.default()` a `Map`'s absent key starts at under `m[k] op= v` (R07.12.9).
///
/// example: `var m = Map<Int, List<Int>>(); m[2].push(5); m[2] == [5]`
pub trait Default:
    /// The type's starting value: `0`, `false`, the empty string, list, map or set.
    ///
    /// cost: \(O(1)\) for the standard implementations
    /// example: `Map<Int, Int>.default().is_empty`
    fn default() -> Self
impl Default for Int:
    fn default() -> Int = 0
impl Default for U64:
    fn default() -> U64 = U64(0)
impl Default for I128:
    fn default() -> I128 = I128(0)
impl Default for Bool:
    fn default() -> Bool = false
impl Default for Str:
    fn default() -> Str = ""
impl<T> Default for List<T>:
    fn default() -> List<T> = []
impl<K, V> Default for Map<K, V>:
    fn default() -> Map<K, V> = Map<K, V>()
impl<T> Default for Set<T>:
    fn default() -> Set<T> = Set<T>()
