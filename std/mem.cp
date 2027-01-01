//! Moving values between places. Core re-exports `swap`.
//!
//! start: `swap`
//! example: `var a = 1; var b = 2; swap(mut a, mut b); (a, b) == (2, 1)`

use std.seq.{IndexedMut, Row, Slice}

trait SwapCells:
    fn exchange(mut self, mut other: Self)

fn exchange_cells<S: IndexedMut<K, T>, K: Domain, T>(mut a: S, mut b: S):
    assert a.len == b.len
    for i in 0..a.len:
        let (x, y) = (a.keys.nth(i), b.keys.nth(i))
        (a[x], b[y]) = (b[y], a[x])

impl<S: IndexedMut<K, T>, K: Domain, T> SwapCells for Slice<S>:
    fn exchange(mut self, mut other: Slice<S>) = exchange_cells(mut self, mut other)

impl<G: IndexedMut<(R, C), T>, R: Domain, C: Domain, T> SwapCells for Row<R, C, T, G>:
    fn exchange(mut self, mut other: Row<R, C, T, G>) = exchange_cells(mut self, mut other)

// Keep the parallel assignment as a whole function so ownership can
// transfer the two buffers directly (R05.5.3).
fn exchange_values<T>(mut a: T, mut b: T):
    (a, b) = (b, a)

/// `swap(mut a, mut b)`: each place takes the other's value (R05.8.2).
///
/// cost: constant time for lists, linear in the number of cells for rows and slices
/// traps: swapping slices of unequal lengths
/// example: `var a = [1, 2]; var b = [3]; swap(mut a, mut b); a == [3] and b == [1, 2]`
pub fn swap<T>(mut a: T, mut b: T):
    if T: SwapCells:
        a.exchange(mut b)
    else:
        exchange_values(mut a, mut b)
