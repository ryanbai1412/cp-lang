//! Reading and writing text from engine storage.
use super::*;

impl Obj {
    fn chars(&self, stride: usize, n: usize) -> impl Iterator<Item = R<char>> + '_ {
        self.words
            .iter()
            .step_by(stride)
            .take(n)
            .map(|&w| byte(w).map(char::from))
    }
}

fn byte(w: u64) -> R<u8> {
    u8::try_from(w).or_else(|_| broken("a Char word past a byte"))
}

impl M<'_> {
    /// The first `n` characters of the storage in `s`, registers of the frame at `fp` (`ops::out_len`).
    pub(super) fn text(&self, fp: usize, s: Reg, n: Reg) -> R<String> {
        let (h, stride, len) = self.text_parts(fp, s, n)?;
        self.heap[h].chars(stride, len).collect()
    }
    fn text_parts(&self, fp: usize, s: Reg, n: Reg) -> R<(usize, usize, usize)> {
        let h = self.stack[fp + s as usize] as u32;
        if h == 0 {
            return broken("text of non-storage");
        }
        let o = &self.heap[h as usize];
        let stride = self.size(o.elem).max(1);
        let n = ops::out_len(self.stack[fp + n as usize] as i64, o.len)?;
        Ok((h as usize, stride, n))
    }

    pub(super) fn write_text(&mut self, fp: usize, s: Reg, n: Reg, fd: u8) -> R<()> {
        if fd != 2 && self.out.showing() {
            // Stream directly from storage. A single displayed value can
            // be much larger than the entire recording budget.
            let (h, stride, len) = self.text_parts(fp, s, n)?;
            for ch in self.heap[h].chars(stride, len) {
                if !self.out.capture(ch?) {
                    break;
                }
            }
        } else {
            let text = self.text(fp, s, n)?;
            if fd == 2 {
                self.out.err.push_str(&text);
                self.cases.debug(self.out.text.len(), self.out.err.len());
            } else {
                self.out.text.push_str(&text);
            }
        }
        Ok(())
    }
}
