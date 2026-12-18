/// Flag register (F) bits.
pub mod flags {
    pub const C: u8 = 1 << 0;
    pub const N: u8 = 1 << 1;
    pub const PV: u8 = 1 << 2;
    /// Undocumented copy of bit 3 of a result.
    pub const X: u8 = 1 << 3;
    pub const H: u8 = 1 << 4;
    /// Undocumented copy of bit 5 of a result.
    pub const Y: u8 = 1 << 5;
    pub const Z: u8 = 1 << 6;
    pub const S: u8 = 1 << 7;
}

/// Programmer-visible registers, plus the internal state that software can
/// observe: WZ (also called MEMPTR) and Q leak into the X/Y flags, P into
/// P/V when an interrupt follows LD A,I or LD A,R.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Registers {
    pub a: u8,
    pub f: u8,
    pub b: u8,
    pub c: u8,
    pub d: u8,
    pub e: u8,
    pub h: u8,
    pub l: u8,
    pub af_: u16,
    pub bc_: u16,
    pub de_: u16,
    pub hl_: u16,
    pub ix: u16,
    pub iy: u16,
    pub sp: u16,
    pub pc: u16,
    pub i: u8,
    pub r: u8,
    /// Internal address register, visible through X/Y after `BIT n,(HL)`.
    pub wz: u16,
    /// F as set by the last instruction if it changed the flags, else 0.
    /// Used by SCF and CCF for X/Y.
    pub q: u8,
    /// Set when the last instruction was LD A,I or LD A,R: if a maskable
    /// interrupt is accepted right after it, P/V is cleared (NMOS bug).
    pub p: bool,
    pub iff1: bool,
    pub iff2: bool,
    /// Interrupt mode: 0, 1 or 2.
    pub im: u8,
}

impl Registers {
    pub fn af(&self) -> u16 {
        u16::from_be_bytes([self.a, self.f])
    }

    pub fn set_af(&mut self, value: u16) {
        [self.a, self.f] = value.to_be_bytes();
    }

    pub fn bc(&self) -> u16 {
        u16::from_be_bytes([self.b, self.c])
    }

    pub fn set_bc(&mut self, value: u16) {
        [self.b, self.c] = value.to_be_bytes();
    }

    pub fn de(&self) -> u16 {
        u16::from_be_bytes([self.d, self.e])
    }

    pub fn set_de(&mut self, value: u16) {
        [self.d, self.e] = value.to_be_bytes();
    }

    pub fn hl(&self) -> u16 {
        u16::from_be_bytes([self.h, self.l])
    }

    pub fn set_hl(&mut self, value: u16) {
        [self.h, self.l] = value.to_be_bytes();
    }
}
