/// Representation of an integer cell. A loaded value always uses a full Int.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IntCell {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
}
cpl_persist::persist!(
    enum IntCell {
        I8,
        U8,
        I16,
        U16,
        I32,
        U32,
    }
);

impl IntCell {
    /// Can a cell be read at the wider bounds without repacking it (R04.4.24)?
    pub fn fits_unchanged((lo, hi): (i64, i64), (min, max): (i64, i64)) -> bool {
        min <= lo && lo <= hi && hi <= max && Self::for_bounds(lo, hi) == Self::for_bounds(min, max)
    }

    pub fn for_bounds(lo: i64, hi: i64) -> Option<Self> {
        if lo > hi {
            return None;
        }
        if lo >= 0 {
            return if u8::try_from(hi).is_ok() {
                Some(Self::U8)
            } else if u16::try_from(hi).is_ok() {
                Some(Self::U16)
            } else if u32::try_from(hi).is_ok() {
                Some(Self::U32)
            } else {
                None
            };
        }
        if i8::try_from(lo).is_ok() && i8::try_from(hi).is_ok() {
            Some(Self::I8)
        } else if i16::try_from(lo).is_ok() && i16::try_from(hi).is_ok() {
            Some(Self::I16)
        } else if i32::try_from(lo).is_ok() && i32::try_from(hi).is_ok() {
            Some(Self::I32)
        } else {
            None
        }
    }
    pub fn bytes(self) -> i64 {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 => 4,
        }
    }
}

impl IntCell {
    /// The engines address individual cells but allocate buffers in whole words.
    pub fn filled(self, len: usize, value: i64) -> Vec<u64> {
        let bits = self.bytes() as usize * 8;
        let mask = (1u64 << bits) - 1;
        let repeated = (value as u64 & mask) * (u64::MAX / mask);
        vec![repeated; len.div_ceil(64 / bits)]
    }

    pub fn load(self, words: &[u64], i: usize) -> i64 {
        let bits = self.bytes() as usize * 8;
        let per = 64 / bits;
        let x = words[i / per] >> ((i % per) * bits);
        match self {
            Self::U8 => x as u8 as i64,
            Self::I8 => x as i8 as i64,
            Self::U16 => x as u16 as i64,
            Self::I16 => x as i16 as i64,
            Self::U32 => x as u32 as i64,
            Self::I32 => x as i32 as i64,
        }
    }

    pub fn store(self, words: &mut [u64], i: usize, value: i64) {
        let bits = self.bytes() as usize * 8;
        let per = 64 / bits;
        let shift = (i % per) * bits;
        let mask = ((1u64 << bits) - 1) << shift;
        let word = &mut words[i / per];
        *word = (*word & !mask) | ((value as u64) << shift & mask);
    }
}

#[test]
fn signed_and_unsigned_cells_keep_their_neighbors() {
    for (lo, hi, width) in [
        (-128, 127, 1),
        (0, 255, 1),
        (-32768, 32767, 2),
        (0, 65535, 2),
        (-2147483648, 2147483647, 4),
        (0, 4294967295, 4),
    ] {
        let cell = IntCell::for_bounds(lo, hi).unwrap();
        assert_eq!(cell.bytes(), width);
        let mut words = cell.filled(17, hi);
        assert_eq!(words.len(), (17 * width as usize).div_ceil(8));
        for i in (0..17).step_by(2) {
            cell.store(&mut words, i, lo);
        }
        for i in 0..17 {
            assert_eq!(cell.load(&words, i), if i % 2 == 0 { lo } else { hi });
        }
    }
    assert_eq!(IntCell::for_bounds(-1, 255), Some(IntCell::I16));
    assert_eq!(IntCell::for_bounds(-1, 4294967295), None);
    assert_eq!(IntCell::for_bounds(0, 4294967296), None);
}
