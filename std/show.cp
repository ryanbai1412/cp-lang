//! Printing, as ordinary CP: a type is printed by its `Show` impl, and `print` and `write` take
//! any number of values through the `ShowAll` tuple they pack into (R10.3). Core re-exports
//! `Show`, `print` and `write`, so no module imports them.
//!
//! start: `print`, `write`, `Show`, `Fmt`
//! example: `print(1, "a", [2, 3], sep: ",")`
use std.tuple.{
    Tuple1,
    Tuple2,
    Tuple3,
    Tuple4,
    Tuple5,
    Tuple6,
    Tuple7,
    Tuple8,
    Tuple9,
    Tuple10,
    Tuple11,
    Tuple12,
}

use std.io.{io}
use std.raw.{raw_get, check_range, fields}

/// How a value prints, and how an interpolated string formats it (R10.3). `Bool` and `?T` are
/// not `Show` (R10.3.3, R10.3.7). Records and structs whose fields all have it print their fields
/// joined, unless they write their own (R10.3.5).
///
/// example: `fn text<T: Show>(x: T) -> Str = x.show(); text(42) == "42"`
@role(derive_fields)
pub trait Show:
    /// Appends the value to `out`; `sep`, when the caller gives one, joins a sequence's elements.
    ///
    /// cost: formatting the value and appending the resulting characters
    /// example: `var s = "a="; [2, 4].write_to(mut s, Some(",")); s == "a=2,4"`
    fn write_to(self, mut out: Str, sep: ?Str):
        out.append(self.show())
    /// Return the default text of this value.
    ///
    /// cost: formatting the value into a new string
    /// example: `[2, 3].show() == "2 3"`
    fn show(self) -> Str:
        var s = Str()
        self.write_to(mut s, None)
        s
    /// What follows the value in a sequence printed without `sep:`: a space, or a line for a
    /// value with parts (R10.3.5, R10.3.6).
    ///
    /// cost: one character appended for the default separator
    /// example: `var s = "x"; 1.gap(mut s); s == "x "`
    fn gap(self, mut out: Str):
        out.push(' ')
    /// Appends it as `fmt` says: each `F64` with its decimals and each counted position in its
    /// base (`precision:`, `"{x:.3}"`, `io.base`, R10.3.2, R10.3.4).
    ///
    /// cost: formatting the value and appending the resulting characters
    /// example: `var s = Str(); 1.5.write_fmt(mut s, None, Fmt(Some(2), 0, None)); s == "1.50"`
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self.write_to(mut out, sep)

/// How `print` and interpolation write a value: `digits` decimals for an `F64` when given,
/// the `base` a counted domain's positions print in, and the text of `print`'s `none:` for an
/// absent element (R10.2.2, R10.3.1, R10.3.2, R10.3.4).
///
/// example: `let f = Fmt(Some(2), 0, None); f.digits == Some(2)`
pub struct Fmt:
    pub digits: ?Int
    pub base: Int
    pub none: ?Str
    /// Whether a range writes its ends, `lo..=last by step`, not each value: how a trace shows
    /// one, on every runner (Rtrace.8).
    pub ends: Bool = false

/// The caller's `io`, with `digits` decimals when given and `io.precision`'s otherwise.
fn fmt_of(digits: ?Int) -> Fmt uses io:
    if let k = digits: Fmt(Some(k), io.base, None) else: Fmt(io.precision, io.base, None)

/// `fmt_of(digits)`, writing an absent element as `none` is written.
fn fmt_none<N: Show>(digits: ?Int, none: N) -> Fmt uses io:
    let f = fmt_of(digits)
    Fmt(f.digits, f.base, Some(shown(none, f)))

/// `x` as `fmt` writes it.
fn shown<T: Show>(x: T, fmt: Fmt) -> Str:
    var s = Str()
    x.write_fmt(mut s, None, fmt)
    s

/// `sep`, or the space a tuple's fields are joined by.
fn put_sep(mut out: Str, sep: ?Str):
    if let s = sep: out.append(s)
    else: out.push(' ')

/// Each piece of an interpolated string, in turn, padded on the left to `width` with spaces or,
/// after any sign, zeros (`"{x:6}"`, `"{x:04}"`, `"{x:.3}"`, R10.3.2).
@role(interpolation)
fn put_piece<T: Show>(mut out: Str, x: T, width: Int, zero: Bool, digits: ?Int) uses io:
    let fmt = fmt_of(digits)
    if width == 0:
        x.write_fmt(mut out, None, fmt)
        return
    var s = Str()
    x.write_fmt(mut s, None, fmt)
    let sign = zero and s.len > 0 and s.chars[0] == '-'
    if sign: out.push('-')
    for i in s.len..width: out.push(if zero: '0' else: ' ')
    var skip = sign
    for c in s:
        if skip: skip = false
        else: out.push(c)

/// Values walked one at a time: the first, and a pack of the rest or `()`; a struct's fields
/// and a variadic tuple's parts show through it.
///
/// example: `let p = Pack(2, Pack(3, ())); p.head + p.tail.head == 5`
@role(pack)
pub struct Pack<H, T>:
    pub head: H
    pub tail: T

/// `print` without `none:`: each value is `Show`, so a `?T` sequence is refused (R10.3.7).
///
/// example: `print(2, 5); true`
pub struct Bare
/// `print(xs, none: d)`: a `?T` or a sequence of `?T` is a value too (R10.3.1).
///
/// example: `let x: ?Int = None; print(x, none: "-"); true`
pub struct WithNone

/// One of the values `print` takes: any `Show`, and under `WithNone` a `?T` or a `?T` sequence.
///
/// example: `fn part<T: ShowPart<Bare>>(x: T, mut s: Str) = x.write_part(mut s, None, Fmt(None, 0, None)); var s = Str(); part(12, mut s); s == "12"`
pub trait ShowPart<M>:
    /// Append one argument to `out`, using the output mode for absent values.
    ///
    /// cost: one formatted value or its replacement text
    /// example: `let x: ?Int = None; var s = Str(); x.write_part(mut s, None, Fmt(None, 0, Some("-"))); s == "-"`
    fn write_part(self, mut out: Str, sep: ?Str, fmt: Fmt)

impl<T: Show, M> ShowPart<M> for T:
    fn write_part(self, mut out: Str, sep: ?Str, fmt: Fmt) = self.write_fmt(mut out, sep, fmt)

/// The values `print` takes, each a `ShowPart<M>`.
trait ShowAll<M>:
    /// Appends them, the ones after `out`'s first `start` characters joined by `sep`; one value
    /// alone is joined inside by `sep` (`print(xs, sep: ",")`).
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt)
    fn ends(self) -> Bool = false

impl<M> ShowAll<M> for ():
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt) = ()
    fn ends(self) -> Bool = true

impl<H: ShowPart<M>, T: ShowAll<M>, M> ShowAll<M> for Pack<H, T>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt):
        if first and self.tail.ends():
            self.head.write_part(mut out, sep, fmt)
        else:
            let at = out.len
            if at > start: put_sep(mut out, sep)
            let mark = out.len
            self.head.write_part(mut out, None, fmt)
            // A value that writes nothing, such as an empty sequence, takes no separator
            // (R10.3.9).
            if out.len == mark: out.chars.truncate(at)
        self.tail.write_all(mut out, sep, false, start, fmt)

impl<A: ShowPart<M>, M> ShowAll<M> for Tuple1<A>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt):
        // A lone argument uses sep inside the value. Only a pack's tail
        // needs to handle a separator between arguments.
        if first: self._0.write_part(mut out, sep, fmt)
        else: Pack(self._0, ()).write_all(mut out, sep, false, start, fmt)

impl<A: ShowPart<M>, B: ShowPart<M>, M> ShowAll<M> for Tuple2<A, B>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt) =
        Pack(self._0, Pack(self._1, ())).write_all(mut out, sep, first, start, fmt)

impl<A: ShowPart<M>, B: ShowPart<M>, C: ShowPart<M>, M> ShowAll<M> for Tuple3<A, B, C>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt) =
        Pack(self._0, Pack(self._1, Pack(self._2, ()))).write_all(mut out, sep, first, start, fmt)

impl<A: ShowPart<M>, B: ShowPart<M>, C: ShowPart<M>, E: ShowPart<M>, M> ShowAll<M> for Tuple4<A, B, C, E>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt) =
        Pack(
            self._0,
            Pack(self._1, Pack(self._2, Pack(self._3, ()))),
        ).write_all(mut out, sep, first, start, fmt)

impl<A: ShowPart<M>, B: ShowPart<M>, C: ShowPart<M>, E: ShowPart<M>, F: ShowPart<M>, M> ShowAll<M> for Tuple5<A, B, C, E, F>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt) =
        Pack(
            self._0,
            Pack(self._1, Pack(self._2, Pack(self._3, Pack(self._4, ())))),
        ).write_all(mut out, sep, first, start, fmt)

impl<A: ShowPart<M>, B: ShowPart<M>, C: ShowPart<M>, E: ShowPart<M>, F: ShowPart<M>, G: ShowPart<M>, M> ShowAll<M> for Tuple6<A, B, C, E, F, G>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt) =
        Pack(
            self._0,
            Pack(self._1, Pack(self._2, Pack(self._3, Pack(self._4, Pack(self._5, ()))))),
        ).write_all(mut out, sep, first, start, fmt)

impl<A: ShowPart<M>, B: ShowPart<M>, C: ShowPart<M>, E: ShowPart<M>, F: ShowPart<M>, G: ShowPart<M>, H: ShowPart<M>, M> ShowAll<M> for Tuple7<A, B, C, E, F, G, H>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt) =
        Pack(
            self._0,
            Pack(
                self._1,
                Pack(self._2, Pack(self._3, Pack(self._4, Pack(self._5, Pack(self._6, ()))))),
            ),
        ).write_all(mut out, sep, first, start, fmt)

impl<A: ShowPart<M>, B: ShowPart<M>, C: ShowPart<M>, E: ShowPart<M>, F: ShowPart<M>, G: ShowPart<M>, H: ShowPart<M>, J: ShowPart<M>, M> ShowAll<M> for Tuple8<A, B, C, E, F, G, H, J>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt) =
        Pack(
            self._0,
            Pack(
                self._1,
                Pack(
                    self._2,
                    Pack(self._3, Pack(self._4, Pack(self._5, Pack(self._6, Pack(self._7, ()))))),
                ),
            ),
        ).write_all(mut out, sep, first, start, fmt)

impl<A: ShowPart<M>, B: ShowPart<M>, C: ShowPart<M>, E: ShowPart<M>, F: ShowPart<M>, G: ShowPart<M>, H: ShowPart<M>, J: ShowPart<M>, K: ShowPart<M>, M> ShowAll<M> for Tuple9<A, B, C, E, F, G, H, J, K>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt) =
        Pack(
            self._0,
            Pack(
                self._1,
                Pack(
                    self._2,
                    Pack(
                        self._3,
                        Pack(
                            self._4,
                            Pack(self._5, Pack(self._6, Pack(self._7, Pack(self._8, ())))),
                        ),
                    ),
                ),
            ),
        ).write_all(mut out, sep, first, start, fmt)

impl<A: ShowPart<M>, B: ShowPart<M>, C: ShowPart<M>, E: ShowPart<M>, F: ShowPart<M>, G: ShowPart<M>, H: ShowPart<M>, J: ShowPart<M>, K: ShowPart<M>, L: ShowPart<M>, M> ShowAll<M> for Tuple10<A, B, C, E, F, G, H, J, K, L>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt) =
        Pack(
            self._0,
            Pack(
                self._1,
                Pack(
                    self._2,
                    Pack(
                        self._3,
                        Pack(
                            self._4,
                            Pack(
                                self._5,
                                Pack(self._6, Pack(self._7, Pack(self._8, Pack(self._9, ())))),
                            ),
                        ),
                    ),
                ),
            ),
        ).write_all(mut out, sep, first, start, fmt)

impl<A: ShowPart<Q>, B: ShowPart<Q>, C: ShowPart<Q>, E: ShowPart<Q>, F: ShowPart<Q>, G: ShowPart<Q>, H: ShowPart<Q>, J: ShowPart<Q>, K: ShowPart<Q>, L: ShowPart<Q>, M: ShowPart<Q>, Q> ShowAll<Q> for Tuple11<A, B, C, E, F, G, H, J, K, L, M>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt) =
        Pack(
            self._0,
            Pack(
                self._1,
                Pack(
                    self._2,
                    Pack(
                        self._3,
                        Pack(
                            self._4,
                            Pack(
                                self._5,
                                Pack(
                                    self._6,
                                    Pack(self._7, Pack(self._8, Pack(self._9, Pack(self._10, ())))),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ).write_all(mut out, sep, first, start, fmt)

impl<A: ShowPart<Q>, B: ShowPart<Q>, C: ShowPart<Q>, E: ShowPart<Q>, F: ShowPart<Q>, G: ShowPart<Q>, H: ShowPart<Q>, J: ShowPart<Q>, K: ShowPart<Q>, L: ShowPart<Q>, M: ShowPart<Q>, N: ShowPart<Q>, Q> ShowAll<Q> for Tuple12<A, B, C, E, F, G, H, J, K, L, M, N>:
    fn write_all(self, mut out: Str, sep: ?Str, first: Bool, start: Int, fmt: Fmt) =
        Pack(
            self._0,
            Pack(
                self._1,
                Pack(
                    self._2,
                    Pack(
                        self._3,
                        Pack(
                            self._4,
                            Pack(
                                self._5,
                                Pack(
                                    self._6,
                                    Pack(
                                        self._7,
                                        Pack(
                                            self._8,
                                            Pack(self._9, Pack(self._10, Pack(self._11, ()))),
                                        ),
                                    ),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ).write_all(mut out, sep, first, start, fmt)

/// The fields of a record or struct, joined by spaces; a sequence of them prints one per line
/// (R10.3.5).
impl<H: Show, T: ShowAll<Bare>> Show for Pack<H, T>:
    fn write_to(self, mut out: Str, sep: ?Str):
        self.write_all(mut out, None, true, out.len, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self.write_all(mut out, None, true, out.len, fmt)
    fn gap(self, mut out: Str):
        out.push('\n')

/// `print(x, y)`: the values joined by `sep`, then `end`; `precision: k` gives each `F64` `k`
/// decimals (R10.3.1, R10.3.4).
///
/// cost: formatting the values and writing the resulting line
/// example: `print(2, 3, sep: ","); true`
@role(print)
pub fn print<Ts: ShowAll<Bare>>(
    ..xs: Ts,
    sep: ?Str = None,
    end: Str = "\n",
    precision: ?Int = None,
) uses io:
    put_line(xs, sep, end, fmt_of(precision))

/// `print(xs, none: d)`: a `None`, alone or as an element of a `?T` sequence, printed as `d`
/// (R10.3.1).
///
/// cost: formatting and writing each value or its replacement
/// example: `let xs: List<?Int> = [Some(3), None]; print(xs, none: "-"); true`
pub fn print<Ts: ShowAll<WithNone>, N: Show>(
    ..xs: Ts,
    sep: ?Str = None,
    end: Str = "\n",
    none: N,
    precision: ?Int = None,
) uses io:
    put_line(xs, sep, end, fmt_none(precision, none))

/// `print` without the line's end.
///
/// cost: formatting the values and writing the resulting characters
/// example: `write(1, 2, sep: ","); true`
@role(write)
pub fn write<Ts: ShowAll<Bare>>(..xs: Ts, sep: ?Str = None, precision: ?Int = None) uses io:
    put_line(xs, sep, "", fmt_of(precision))

/// The solution an `@interactor` talks to: `send` writes it a line, `recv` reads what it printed
/// (R06.4.3). `cpl run` hands one to the file's `@interactor` fn, which runs against the solution.
///
/// example: `let judge = Interactor(); judge.send(3); true`
@role(interactor)
pub struct Interactor():
    /// Write the values to the solution as `print(..xs)` writes a line. It reaches the solution
    /// before the next `recv` waits for an answer, or at the end, as any read flushes first (R10.4).
    ///
    /// cost: as `print`'s
    /// traps: never
    ///
    /// example: `let judge = Interactor(); judge.send(1, 2); true`
    pub fn send<Ts: ShowAll<Bare>>(self, ..xs: Ts) uses io = put_line(xs, None, "\n", fmt_of(None))

    /// The next value the solution printed, read as `read<T>()` reads input.
    /// Outside an interactor there is no solution to read from (R0001).
    ///
    /// cost: the read of one `T`
    /// traps: when the solution's output ends first, or what it printed is not a valid `T`
    ///
    /// example: `let j = Interactor(); j.recv<Int>() == 42` (traps R0001)
    pub fn recv<T: Read>(self) -> T uses io:
        swap_input()
        let v: T = read()
        swap_input()
        v

/// `read_output<T>()`: in a `@check` fn, the next value of the output being checked, read as
/// `read<T>()` reads input; what runs the checker gives it that output as `Interactor.recv` reads
/// the solution's (R06.4.3, lib/random-stress Checkers).
///
/// cost: the read of one `T`
/// traps: when no output is being checked, the output ends first, or it is not a valid `T`
///
/// example: `read_output<Int>() == 42` (traps R0001)
pub fn read_output<T: Read>() -> T uses io:
    swap_input()
    let v: T = read()
    swap_input()
    v

/// Reads take the solution's output from here, and the hidden test again after the next swap:
/// what `Interactor.recv` reads between two (R06.4.3).
fn swap_input() = @intrinsic("swap_input")

/// What a trace shows of a value: the text `write(x)` gives, which each event keeps instead
/// of printing it (contract 8), but a range by its ends (Rtrace.8).
@role(trace)
fn traced<T: Show>(x: T) uses io:
    var line = Str()
    x.write_fmt(mut line, None, Fmt(io.precision, io.base, None, ends: true))
    line.write_out()

/// Local inspection uses the trace spelling of a Boolean, independent of judge answers.
///
/// example: `debug(1 < 2) == true`
pub struct DebugLine

/// Local formatting for `debug`. A value with `Show` uses its usual text unless it supplies a
/// more informative inspection.
///
/// example: `debug([true, false]).len == 2`
@role(derive_named)
pub trait Inspect:
    /// Append one value to the diagnostic line.
    ///
    /// cost: formatting one value
    /// example: `var s = Str(); true.inspect(mut s, Fmt(None, 0, None)); s == "true"`
    fn inspect(self, mut out: Str, fmt: Fmt)

impl<T: Show> Inspect for T:
    fn inspect(self, mut out: Str, fmt: Fmt) = self.write_fmt(mut out, None, fmt)

// The compiler pairs each field with its name. Recurse over the borrowed pack,
// so inspecting a record never clones a field.
trait InspectFields:
    fn inspect_fields(self, mut out: Str, fmt: Fmt)

impl InspectFields for ():
    fn inspect_fields(self, mut out: Str, fmt: Fmt) = ()

impl<H: Inspect, T: InspectFields> InspectFields for Pack<Pack<Str, H>, T>:
    fn inspect_fields(self, mut out: Str, fmt: Fmt):
        out.append(", ")
        self.inspect_entry(mut out, fmt)

impl<H: Inspect, T: InspectFields> Inspect for Pack<Pack<Str, H>, T>:
    fn inspect(self, mut out: Str, fmt: Fmt):
        out.push('(')
        self.inspect_entry(mut out, fmt)
        out.push(')')

impl<H: Inspect, T: InspectFields> Pack<Pack<Str, H>, T>:
    fn inspect_entry(self, mut out: Str, fmt: Fmt):
        out.append(self.head.head)
        out.append(": ")
        self.head.tail.inspect(mut out, fmt)
        self.tail.inspect_fields(mut out, fmt)

fn bool_text(x: Bool) -> Str = if x: "true" else: "false"

impl ShowPart<DebugLine> for Bool:
    fn write_part(self, mut out: Str, sep: ?Str, fmt: Fmt) = self.inspect(mut out, fmt)

impl Inspect for ():
    fn inspect(self, mut out: Str, fmt: Fmt) = out.append("()")

impl Inspect for Bool:
    fn inspect(self, mut out: Str, fmt: Fmt) = out.append(bool_text(self))

impl<T: Inspect> Inspect for ?T:
    fn inspect(self, mut out: Str, fmt: Fmt):
        if let x = self:
            out.append("Some(")
            x.inspect(mut out, fmt)
            out.push(')')
        else: out.append("None")

impl<T: Inspect> Inspect for List<T>:
    fn inspect(self, mut out: Str, fmt: Fmt):
        out.push('[')
        var first = true
        for x in self:
            if not first: out.append(", ")
            x.inspect(mut out, fmt)
            first = false
        out.push(']')

impl<D: Domain, T: Inspect> Inspect for Array<D, T>:
    fn inspect(self, mut out: Str, fmt: Fmt):
        out.push('[')
        let rows = D.count > 0 and D.row_starts(D.count)
        if rows: out.push('[')
        var i = 0
        for x in self:
            if i > 0:
                if D.row_starts(i): out.append("], [")
                else: out.append(", ")
            x.inspect(mut out, fmt)
            i += 1
        if rows: out.push(']')
        out.push(']')

fn inspect_tuple<T>(x: T, mut out: Str, fmt: Fmt) where fields(T): Inspect:
    out.push('(')
    var first = true
    for v in fields(x):
        if not first: out.append(", ")
        v.inspect(mut out, fmt)
        first = false
    out.push(')')

impl<A: Inspect> Inspect for Tuple1<A>:
    fn inspect(self, mut out: Str, fmt: Fmt) = inspect_tuple(self, mut out, fmt)

impl<A: Inspect, B: Inspect> Inspect for Tuple2<A, B>:
    fn inspect(self, mut out: Str, fmt: Fmt) = inspect_tuple(self, mut out, fmt)

impl<A: Inspect, B: Inspect, C: Inspect> Inspect for Tuple3<A, B, C>:
    fn inspect(self, mut out: Str, fmt: Fmt) = inspect_tuple(self, mut out, fmt)

impl<A: Inspect, B: Inspect, C: Inspect, D: Inspect> Inspect for Tuple4<A, B, C, D>:
    fn inspect(self, mut out: Str, fmt: Fmt) = inspect_tuple(self, mut out, fmt)

impl<A: Inspect, B: Inspect, C: Inspect, D: Inspect, E: Inspect> Inspect for Tuple5<A, B, C, D, E>:
    fn inspect(self, mut out: Str, fmt: Fmt) = inspect_tuple(self, mut out, fmt)

impl<A: Inspect, B: Inspect, C: Inspect, D: Inspect, E: Inspect, F: Inspect> Inspect for Tuple6<A, B, C, D, E, F>:
    fn inspect(self, mut out: Str, fmt: Fmt) = inspect_tuple(self, mut out, fmt)

impl<A: Inspect, B: Inspect, C: Inspect, D: Inspect, E: Inspect, F: Inspect, G: Inspect> Inspect for Tuple7<A, B, C, D, E, F, G>:
    fn inspect(self, mut out: Str, fmt: Fmt) = inspect_tuple(self, mut out, fmt)

impl<A: Inspect, B: Inspect, C: Inspect, D: Inspect, E: Inspect, F: Inspect, G: Inspect, H: Inspect> Inspect for Tuple8<A, B, C, D, E, F, G, H>:
    fn inspect(self, mut out: Str, fmt: Fmt) = inspect_tuple(self, mut out, fmt)

impl<A: Inspect, B: Inspect, C: Inspect, D: Inspect, E: Inspect, F: Inspect, G: Inspect, H: Inspect, I: Inspect> Inspect for Tuple9<A, B, C, D, E, F, G, H, I>:
    fn inspect(self, mut out: Str, fmt: Fmt) = inspect_tuple(self, mut out, fmt)

impl<A: Inspect, B: Inspect, C: Inspect, D: Inspect, E: Inspect, F: Inspect, G: Inspect, H: Inspect, I: Inspect, J: Inspect> Inspect for Tuple10<A, B, C, D, E, F, G, H, I, J>:
    fn inspect(self, mut out: Str, fmt: Fmt) = inspect_tuple(self, mut out, fmt)

impl<A: Inspect, B: Inspect, C: Inspect, D: Inspect, E: Inspect, F: Inspect, G: Inspect, H: Inspect, I: Inspect, J: Inspect, K: Inspect> Inspect for Tuple11<A, B, C, D, E, F, G, H, I, J, K>:
    fn inspect(self, mut out: Str, fmt: Fmt) = inspect_tuple(self, mut out, fmt)

impl<A: Inspect, B: Inspect, C: Inspect, D: Inspect, E: Inspect, F: Inspect, G: Inspect, H: Inspect, I: Inspect, J: Inspect, K: Inspect, L: Inspect> Inspect for Tuple12<A, B, C, D, E, F, G, H, I, J, K, L>:
    fn inspect(self, mut out: Str, fmt: Fmt) = inspect_tuple(self, mut out, fmt)

impl Inspect for Str:
    fn inspect(self, mut out: Str, fmt: Fmt):
        out.push('"')
        for c in self:
            if c == '\n': out.append("\\n")
            elif c == '\t': out.append("\\t")
            elif c == '\r': out.append("\\r")
            else:
                if c == '"' or c == '\\': out.push('\\')
                out.push(c)
        out.push('"')

/// `debug(x)` returns `x` and logs `[line N] x = <value>` to stderr in local runs.
/// The judge gets just `x` (Rtrace.4). A Boolean logs as `true` or `false`.
///
/// short: log one value and return it
/// param x: the value to inspect. `debug(a, b)` logs several values on one line.
/// param label: the compiler supplies the line and expression. `label: "mid"` logs `mid = <value>` instead.
/// cost: formatting and writing the line locally, no logging on the judge
/// traps: only if formatting the value traps
/// example: `let x = 3; debug(x + 1) == 4`
/// see: `print` (write the answer to stdout)
@role(debug_line)
@droppable
pub fn debug<T: Inspect>(x: T; label: Str) -> lends(x) T uses io:
    var line = "{label} = "
    x.inspect(mut line, debug_fmt())
    "{line}\n".write_err()
    x

/// `debug(a, b, c)` logs `[line N] a, b, c = 1, 2, 3` to stderr in local runs. It lends its
/// values, so each stays usable, and the judge skips the call (Rtrace.4).
///
/// short: log several values on one line
/// param label: the compiler supplies the line and expressions. `label: "lo, hi"` replaces them.
/// cost: formatting and writing the line locally, no logging on the judge
/// traps: only if formatting a value traps
/// example: `let lo = 1; let hi = 4; debug(lo, hi, lo < hi); true`
/// see: `print` (write the answer to stdout)
@role(debug_all)
pub fn debug<A: Inspect, B: Inspect, Ts>(
    a: A,
    b: B,
    ..rest: Ts,
    label: Str,
) uses io where fields(Ts): Inspect:
    var line = "{label} = "
    let fmt = debug_fmt()
    a.inspect(mut line, fmt)
    line.append(", ")
    b.inspect(mut line, fmt)
    for x in fields(rest):
        line.append(", ")
        x.inspect(mut line, fmt)
    "{line}\n".write_err()

/// How `debug` formats its values: as `print` would, with ranges by their ends (Rtrace.8).
fn debug_fmt() -> Fmt uses io = Fmt(io.precision, io.base, None, ends: true)

/// What a trace shows of a `Bool`, which is not `Show` (R10.3): `true` or `false`.
@role(trace)
fn traced_bool(x: Bool) uses io = write(bool_text(x))

/// What a trace shows of a `?T`, which is not `Show`: `none`, or the value it holds.
@role(trace)
fn traced_option<T: Show>(x: ?T) uses io:
    if let v = x: traced(v) else: write("none")

/// `write(xs, none: d)`, as `print(xs, none: d)` without the line's end.
///
/// cost: formatting and writing each value or its replacement
/// example: `let xs: List<?Int> = [Some(3), None]; write(xs, none: "-"); true`
pub fn write<Ts: ShowAll<WithNone>, N: Show>(
    ..xs: Ts,
    sep: ?Str = None,
    none: N,
    precision: ?Int = None,
) uses io:
    put_line(xs, sep, "", fmt_none(precision, none))

/// Under `none:`, a list or array of `?T` writes each absent element as `fmt.none` (R10.3.1).
impl<T: Show> ShowPart<WithNone> for List<?T>:
    fn write_part(self, mut out: Str, sep: ?Str, fmt: Fmt):
        var first = true
        for x in self:
            put_opt(mut out, x, sep, first, fmt)
            first = false

impl<D: Domain, T: Show> ShowPart<WithNone> for Array<D, ?T>:
    fn write_part(self, mut out: Str, sep: ?Str, fmt: Fmt):
        for i in 0..D.count: put_opt(mut out, self.nth(i), sep, i == 0, fmt)

/// Under `none:`, a single `?T` writes its value, or `fmt.none` when absent (R10.3.7).
impl<T: Show> ShowPart<WithNone> for ?T:
    fn write_part(self, mut out: Str, sep: ?Str, fmt: Fmt) = put_opt(mut out, self, sep, true, fmt)

/// One element of a `?T` sequence, after `sep` or its gap unless it is the first.
fn put_opt<T: Show>(mut out: Str, x: ?T, sep: ?Str, first: Bool, fmt: Fmt):
    if not first:
        if let s = sep: out.append(s)
        elif let v = x: v.gap(mut out)
        else: out.push(' ')
    if let v = x: v.write_fmt(mut out, None, fmt)
    elif let d = fmt.none: out.append(d)

/// The values joined by `sep`, then `end`, written to standard output.
fn put_line<Ts: ShowAll<M>, M>(xs: Ts, sep: ?Str, end: Str, fmt: Fmt):
    var line = Str()
    xs.write_all(mut line, sep, true, 0, fmt)
    line.append(end)
    line.write_out()

impl Show for Int:
    fn write_to(self, mut out: Str, sep: ?Str):
        // The magnitude as a `U64`, so the least `Int` has one too.
        if self < 0:
            out.push('-')
            (U64(0) - U64(self)).write_to(mut out, sep)
        else:
            U64(self).write_to(mut out, sep)

impl Show for I128:
    fn write_to(self, mut out: Str, sep: ?Str):
        if self >= I128(0):
            i128_digits(self, mut out)
        else:
            // `-(self + 1)` does not overflow, so the least `I128` has its digits too.
            out.push('-')
            let m = -(self + I128(1))
            let carry = m % I128(10) == I128(9)
            let high = if carry: m / I128(10) + I128(1) else: m / I128(10)
            if high > I128(0): i128_digits(high, mut out)
            out.push(Char(if carry: 48 else: 49 + Int(m % I128(10))))

/// The digits of `v >= 0`.
fn i128_digits(v: I128, mut out: Str):
    var p = I128(1)
    while v / p >= I128(10): p = p * I128(10)
    var w = v
    while p > I128(0):
        let d = w / p
        out.push(Char(48 + Int(d)))
        w -= d * p
        p = p / I128(10)

impl Show for U64:
    fn write_to(self, mut out: Str, sep: ?Str):
        var v = self
        var p = U64(1)
        while v / p >= U64(10): p = p * U64(10)
        while p > U64(0):
            let d = v / p
            out.push(Char(48 + Int(d)))
            v -= d * p
            p = p / U64(10)

fn f64_bits(x: F64) -> U64 = @intrinsic("f64_bits")

/// `x` with `d` decimals, as C's `%.*f` writes it: its exact binary value `m * 2^e`, times
/// `10^d`, rounded half to even, in limbs of 30 bits (R10.3.4).
fn write_f64(mut out: Str, x: F64, d: Int):
    let b = f64_bits(x)
    if b >> 63 == U64(1): out.push('-')
    let top = Int((b >> 52) & U64(2047))
    var m = Int(b & U64(4503599627370495))
    if top == 2047:
        out.append(if m == 0: "inf" else: "nan")
        return
    var e = -1074
    if top > 0:
        m += 4503599627370496
        e = top - 1075
    // Most values written are exact in `Int`: a whole part that fits, and room to take the
    // fraction's decimals one at a time.
    if e >= -59 and e <= 10:
        write_f64_int(mut out, m, e, d)
        return
    var n = [m % 1073741824, m / 1073741824]
    for i in 0..d / 9: limbs_times(mut n, 1000000000)
    limbs_times(mut n, 10 ** (d % 9))
    if e >= 0:
        for i in 0..e / 29: limbs_times(mut n, 1 << 29)
        limbs_times(mut n, 1 << (e % 29))
    else: n = limbs_halved(n, -e)
    var ds = limbs_digits(mut n)
    while ds.len < d + 1: ds.push('0')
    for i in 0..ds.len:
        let j = ds.len - 1 - i
        out.push(ds[j])
        if j == d and d > 0: out.push('.')

/// `m * 2^e` with `d` decimals, for `e` in `-59..=10`: the whole part, then the fraction a
/// decimal at a time, rounded half to even.
fn write_f64_int(mut out: Str, m: Int, e: Int, d: Int):
    let s = if e < 0: -e else: 0
    var whole = if e < 0: m >> s else: m << e
    var f = if e < 0: m - (whole << s) else: 0
    var ds = List.new()
    for i in 0..d:
        f *= 10
        ds.push(f >> s)
        f -= (f >> s) << s
    let last = if d > 0: ds[d - 1] else: whole
    if s > 0 and (f > 1 << (s - 1) or (f == 1 << (s - 1) and last % 2 == 1)):
        var i = d - 1
        while i >= 0 and ds[i] == 9:
            ds[i] = 0
            i -= 1
        if i >= 0: ds[i] += 1
        else: whole += 1
    whole.write_to(mut out, None)
    if d > 0: out.push('.')
    for k in ds: out.push(Char(48 + k))

/// `n *= k`, for `k` below `2^30`.
fn limbs_times(mut n: List<Int>, k: Int):
    var c = 0
    for i in 0..n.len:
        let v = n[i] * k + c
        n[i] = v % 1073741824
        c = v / 1073741824
    if c > 0: n.push(c)

/// `n / 2^s`, rounded half to even.
fn limbs_halved(n: List<Int>, s: Int) -> List<Int>:
    var q = List.new()
    let w = s / 30
    let r = s % 30
    let p = 1 << r
    for i in w..n.len:
        let hi = if i + 1 < n.len: n[i + 1] % p else: 0
        q.push(n[i] / p + hi * (1073741824 / p))
    let half = limb_bit(n, s - 1)
    var below = false
    for i in 0..n.len:
        if i < (s - 1) / 30: below = below or n[i] != 0
        elif i == (s - 1) / 30: below = below or n[i] % (1 << ((s - 1) % 30)) != 0
    let odd = q.len > 0 and q[0] % 2 == 1
    if half and (below or odd):
        var i = 0
        var c = 1
        while c > 0:
            if i == q.len: q.push(0)
            q[i] += 1
            c = q[i] / 1073741824
            q[i] = q[i] % 1073741824
            i += 1
    q

/// Whether bit `i` of `n` is set.
fn limb_bit(n: List<Int>, i: Int) -> Bool = i / 30 < n.len and n[i / 30] / (1 << (i % 30)) % 2 == 1

/// `n`'s decimal digits, lowest first, without leading zeros; `n` is used up.
fn limbs_digits(mut n: List<Int>) -> List<Char>:
    var ds = List.new()
    var left = true
    while left:
        var r = 0
        var i = n.len - 1
        left = false
        while i >= 0:
            let v = r * 1073741824 + n[i]
            n[i] = v / 1000000000
            r = v % 1000000000
            left = left or n[i] != 0
            i -= 1
        for k in 0..9:
            ds.push(Char(48 + r % 10))
            r = r / 10
    while ds.len > 1 and ds[ds.len - 1] == '0': ds.pop()
    ds

impl Show for F64:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    /// Ten decimals unless a precision is given (R10.3.4).
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        var d = 10
        if let k = fmt.digits: d = k
        check_range(d in 0..=100)
        write_f64(mut out, self, d)

impl Show for Char:
    fn write_to(self, mut out: Str, sep: ?Str):
        out.push(self)
    /// A sequence of `Char` prints with nothing between, like a grid's row (R10.3.6).
    fn gap(self, mut out: Str) = ()

impl Show for Str:
    fn write_to(self, mut out: Str, sep: ?Str):
        out.append(self)

/// A position prints as its integer, a counted domain's in the base `fmt` gives (R04.2.15,
/// R10.3.2).
impl<D: Ordered> Show for D:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        (Int(self) + (if D.counted: fmt.base else: 0)).write_to(mut out, sep)

impl Show for ():
    fn write_to(self, mut out: Str, sep: ?Str) = ()

impl<T: Show> Show for List<T>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        var first = true
        for x in self:
            if not first:
                if let s = sep: out.append(s)
                else: x.gap(mut out)
            x.write_fmt(mut out, None, fmt)
            first = false
    fn gap(self, mut out: Str):
        out.push('\n')

impl<D: Domain, T: Show> Show for Array<D, T>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        // Formatting needs the ordinal for row breaks, never the domain key.
        var i = 0
        for x in self:
            if i > 0:
                if let s = sep: out.append(s)
                elif D.row_starts(i): out.push('\n')
                else: x.gap(mut out)
            x.write_fmt(mut out, None, fmt)
            i += 1
    fn gap(self, mut out: Str):
        out.push('\n')

impl<A: Show> Show for Tuple1<A>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt) = self._0.write_fmt(mut out, None, fmt)

impl<A: Show, B: Show> Show for Tuple2<A, B>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self._0.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._1.write_fmt(mut out, None, fmt)
    fn gap(self, mut out: Str):
        out.push('\n')

impl<A: Show, B: Show, C: Show> Show for Tuple3<A, B, C>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self._0.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._1.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._2.write_fmt(mut out, None, fmt)
    fn gap(self, mut out: Str):
        out.push('\n')

impl<A: Show, B: Show, C: Show, E: Show> Show for Tuple4<A, B, C, E>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self._0.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._1.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._2.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._3.write_fmt(mut out, None, fmt)
    fn gap(self, mut out: Str):
        out.push('\n')

impl<A: Show, B: Show, C: Show, E: Show, F: Show> Show for Tuple5<A, B, C, E, F>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self._0.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._1.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._2.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._3.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._4.write_fmt(mut out, None, fmt)
    fn gap(self, mut out: Str):
        out.push('\n')

impl<A: Show, B: Show, C: Show, E: Show, F: Show, G: Show> Show for Tuple6<A, B, C, E, F, G>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self._0.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._1.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._2.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._3.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._4.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._5.write_fmt(mut out, None, fmt)
    fn gap(self, mut out: Str):
        out.push('\n')

impl<A: Show, B: Show, C: Show, E: Show, F: Show, G: Show, H: Show> Show for Tuple7<A, B, C, E, F, G, H>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self._0.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._1.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._2.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._3.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._4.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._5.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._6.write_fmt(mut out, None, fmt)
    fn gap(self, mut out: Str):
        out.push('\n')

impl<A: Show, B: Show, C: Show, E: Show, F: Show, G: Show, H: Show, J: Show> Show for Tuple8<A, B, C, E, F, G, H, J>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self._0.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._1.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._2.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._3.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._4.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._5.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._6.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._7.write_fmt(mut out, None, fmt)
    fn gap(self, mut out: Str):
        out.push('\n')

impl<A: Show, B: Show, C: Show, E: Show, F: Show, G: Show, H: Show, J: Show, K: Show> Show for Tuple9<A, B, C, E, F, G, H, J, K>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self._0.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._1.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._2.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._3.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._4.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._5.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._6.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._7.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._8.write_fmt(mut out, None, fmt)
    fn gap(self, mut out: Str):
        out.push('\n')

impl<A: Show, B: Show, C: Show, E: Show, F: Show, G: Show, H: Show, J: Show, K: Show, L: Show> Show for Tuple10<A, B, C, E, F, G, H, J, K, L>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self._0.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._1.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._2.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._3.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._4.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._5.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._6.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._7.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._8.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._9.write_fmt(mut out, None, fmt)
    fn gap(self, mut out: Str):
        out.push('\n')

impl<A: Show, B: Show, C: Show, E: Show, F: Show, G: Show, H: Show, J: Show, K: Show, L: Show, M: Show> Show for Tuple11<A, B, C, E, F, G, H, J, K, L, M>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self._0.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._1.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._2.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._3.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._4.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._5.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._6.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._7.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._8.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._9.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._10.write_fmt(mut out, None, fmt)
    fn gap(self, mut out: Str):
        out.push('\n')

impl<A: Show, B: Show, C: Show, E: Show, F: Show, G: Show, H: Show, J: Show, K: Show, L: Show, M: Show, N: Show> Show for Tuple12<A, B, C, E, F, G, H, J, K, L, M, N>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        self._0.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._1.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._2.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._3.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._4.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._5.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._6.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._7.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._8.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._9.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._10.write_fmt(mut out, None, fmt)
        put_sep(mut out, sep)
        self._11.write_fmt(mut out, None, fmt)
    fn gap(self, mut out: Str):
        out.push('\n')
