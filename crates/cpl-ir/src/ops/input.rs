//! The program's input as a run reads it.
use super::*;

/// The program's input; token reads and line reads take from it in turn (R10.2.3). A read
/// that must wait for more of a stream flushes the run's output first (R10.4). The C++
/// runtime reads by the same rows (`skip_space`, `skip_word`, `skip_blank`, `after_token`).
pub struct Input {
    bytes: Vec<u8>,
    at: usize,
    /// Where more bytes come from as the program reads (contract 0's `Io::Stream`); `None`
    /// once it ends.
    more: Option<Box<dyn std::io::Read + Send>>,
    /// The input a swap trades this one for (`Intr::SwapInput`).
    peer: Option<Box<Input>>,
    /// Whether a swap has traded it for its peer, an odd number of times.
    swapped: bool,
}
/// Where an input's reading is (a session's checkpoint): what is read stays kept, so reading
/// can go back to any mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputMark {
    at: usize,
    peer_at: Option<usize>,
    swapped: bool,
}
impl Input {
    pub fn new(bytes: &[u8]) -> Input {
        Input {
            bytes: bytes.to_vec(),
            at: 0,
            more: None,
            peer: None,
            swapped: false,
        }
    }
    /// Input read from `more` as the program asks for it.
    pub fn streamed(more: Box<dyn std::io::Read + Send>) -> Input {
        Input {
            bytes: Vec::new(),
            at: 0,
            more: Some(more),
            peer: None,
            swapped: false,
        }
    }
    /// This input, with `peer` for a swap to trade it for: an `@interactor`'s hidden test and
    /// the solution's output (R06.4.3).
    pub fn with_peer(mut self, peer: Input) -> Input {
        self.peer = Some(Box::new(peer));
        self
    }
    /// Reads take the peer's input from now on, and this one again after the next swap.
    pub fn swap(&mut self) -> Result<(), Fault> {
        let Some(mut peer) = self.peer.take() else {
            return Err(Fault::NoPeer);
        };
        let swapped = !self.swapped;
        std::mem::swap(self, &mut peer);
        self.peer = Some(peer);
        self.swapped = swapped;
        Ok(())
    }
    /// Where its reading is now.
    pub fn saved(&self) -> InputMark {
        InputMark {
            at: self.at,
            peer_at: self.peer.as_ref().map(|p| p.at),
            swapped: self.swapped,
        }
    }
    /// Reading goes back (or on) to `m`, a mark of this input.
    pub fn back_to(&mut self, m: InputMark) {
        if self.swapped != m.swapped {
            let _ = self.swap();
        }
        self.at = m.at;
        if let (Some(p), Some(at)) = (&mut self.peer, m.peer_at) {
            p.at = at;
        }
    }
    /// Whether byte `i` is in the input, reading more until it is or the input ends. Before it
    /// waits for more, `out` goes to the judge, which may be waiting for it to answer.
    fn has(&mut self, out: &mut Written, i: usize) -> bool {
        while i >= self.bytes.len() {
            let Some(more) = &mut self.more else {
                return false;
            };
            out.flush();
            let mut chunk = [0; 1 << 16];
            match more.read(&mut chunk) {
                Ok(0) => self.more = None,
                Ok(n) => self.bytes.extend_from_slice(&chunk[..n]),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => self.more = None,
            }
        }
        true
    }
    /// The next token, past any whitespace. When only spaces, tabs or `\r` follow it on its
    /// line, the line's end is taken too (`rules::after_token`).
    pub fn token(&mut self, out: &mut Written) -> Option<String> {
        let (s, e, k) = loop {
            let b = &self.bytes[self.at..];
            let s = rules::skip_space(b, 0).ok()?;
            let e = rules::skip_word(b, s).ok()?;
            let (k, n) = (rules::skip_blank(b, e).ok()?, b.len());
            if k < n || !self.has(out, self.at + k) {
                break (s, e, k);
            }
        };
        let b = &self.bytes[self.at..];
        let token = (s < e).then(|| String::from_utf8_lossy(&b[s..e]).into_owned());
        self.at += rules::after_token(b, e, k).ok()?;
        token
    }
    /// Whether a token is left.
    pub fn left(&mut self, out: &mut Written) -> bool {
        loop {
            let b = &self.bytes[self.at..];
            let (Ok(s), n) = (rules::skip_space(b, 0), b.len()) else {
                return false;
            };
            if s < n || !self.has(out, self.at + s) {
                return s < n;
            }
        }
    }
    /// The byte `k` past the next one, or `-1` past the end; nothing is taken.
    pub fn peek(&mut self, out: &mut Written, k: i64) -> i64 {
        let i = usize::try_from(k).ok().and_then(|k| self.at.checked_add(k));
        (i.filter(|&i| self.has(out, i))).map_or(-1, |i| i64::from(self.bytes[i]))
    }
    /// The next byte, or `-1` at the end.
    pub fn byte(&mut self, out: &mut Written) -> i64 {
        let c = match self.has(out, self.at) {
            true => i64::from(self.bytes[self.at]),
            false => -1,
        };
        self.at += usize::from(c >= 0);
        c
    }
}
