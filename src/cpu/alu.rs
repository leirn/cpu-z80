//! Arithmetic and logic, with every flag the real CPU produces, including
//! the undocumented X (bit 3) and Y (bit 5).
//!
//! Reference: Sean Young, "The Undocumented Z80 Documented".

use super::Cpu;
use super::registers::flags::{C, H, N, PV, S, X, Y, Z};

/// S, Z, Y and X from an 8-bit result.
pub(super) fn sz53(value: u8) -> u8 {
    let mut f = value & (S | Y | X);
    if value == 0 {
        f |= Z;
    }
    f
}

/// S, Z, Y, X, and P/V as parity (set when the number of 1 bits is even).
pub(super) fn sz53p(value: u8) -> u8 {
    let mut f = sz53(value);
    if value.count_ones().is_multiple_of(2) {
        f |= PV;
    }
    f
}

/// S, Y, X from the high byte of a 16-bit result, Z from all of it.
fn flags16(value: u16) -> u8 {
    let mut f = (value >> 8) as u8 & (S | Y | X);
    if value == 0 {
        f |= Z;
    }
    f
}

impl Cpu {
    /// Sets F and records that this instruction changed the flags (Q).
    pub(super) fn set_flags(&mut self, f: u8) {
        self.regs.f = f;
        self.flags_written = true;
    }

    /// The 8 accumulator operations of `x = 2` and `x = 3, z = 6`:
    /// ADD, ADC, SUB, SBC, AND, XOR, OR, CP.
    pub(super) fn alu(&mut self, operation: u8, value: u8) {
        match operation {
            0 => self.regs.a = self.add8(value, false),
            1 => self.regs.a = self.add8(value, self.regs.f & C != 0),
            2 => self.regs.a = self.sub8(value, false),
            3 => self.regs.a = self.sub8(value, self.regs.f & C != 0),
            4 => {
                self.regs.a &= value;
                self.set_flags(sz53p(self.regs.a) | H);
            }
            5 => {
                self.regs.a ^= value;
                self.set_flags(sz53p(self.regs.a));
            }
            6 => {
                self.regs.a |= value;
                self.set_flags(sz53p(self.regs.a));
            }
            _ => {
                // CP: like SUB without storing, but X and Y come from the operand
                self.sub8(value, false);
                let f = (self.regs.f & !(X | Y)) | (value & (X | Y));
                self.set_flags(f);
            }
        }
    }

    fn add8(&mut self, value: u8, carry: bool) -> u8 {
        let a = self.regs.a;
        let sum = a as u16 + value as u16 + carry as u16;
        let result = sum as u8;
        let mut f = sz53(result);
        if (a ^ value ^ result) & 0x10 != 0 {
            f |= H;
        }
        if (a ^ result) & (value ^ result) & 0x80 != 0 {
            f |= PV;
        }
        if sum > 0xff {
            f |= C;
        }
        self.set_flags(f);
        result
    }

    pub(super) fn sub8(&mut self, value: u8, carry: bool) -> u8 {
        let a = self.regs.a;
        let difference = a as i16 - value as i16 - carry as i16;
        let result = difference as u8;
        let mut f = sz53(result) | N;
        if (a ^ value ^ result) & 0x10 != 0 {
            f |= H;
        }
        if (a ^ value) & (a ^ result) & 0x80 != 0 {
            f |= PV;
        }
        if difference < 0 {
            f |= C;
        }
        self.set_flags(f);
        result
    }

    /// INC r: C is kept.
    pub(super) fn inc8(&mut self, value: u8) -> u8 {
        let result = value.wrapping_add(1);
        let mut f = (self.regs.f & C) | sz53(result);
        if value & 0x0f == 0x0f {
            f |= H;
        }
        if value == 0x7f {
            f |= PV;
        }
        self.set_flags(f);
        result
    }

    /// DEC r: C is kept.
    pub(super) fn dec8(&mut self, value: u8) -> u8 {
        let result = value.wrapping_sub(1);
        let mut f = (self.regs.f & C) | sz53(result) | N;
        if value & 0x0f == 0 {
            f |= H;
        }
        if value == 0x80 {
            f |= PV;
        }
        self.set_flags(f);
        result
    }

    /// ADD HL,rr: S, Z and P/V are kept, H is the carry from bit 11, X and Y
    /// come from the high byte of the result.
    pub(super) fn add16(&mut self, left: u16, right: u16) -> u16 {
        let sum = left as u32 + right as u32;
        let result = sum as u16;
        let mut f = (self.regs.f & (S | Z | PV)) | ((result >> 8) as u8 & (X | Y));
        if (left ^ right ^ result) & 0x1000 != 0 {
            f |= H;
        }
        if sum > 0xffff {
            f |= C;
        }
        self.set_flags(f);
        result
    }

    /// ADC HL,rr: S and Z from the 16-bit result, X/Y from its high byte,
    /// H from bit 11, P/V overflow.
    pub(super) fn adc16(&mut self, left: u16, right: u16) -> u16 {
        let sum = left as u32 + right as u32 + (self.regs.f & C) as u32;
        let result = sum as u16;
        let mut f = flags16(result);
        if (left ^ right ^ result) & 0x1000 != 0 {
            f |= H;
        }
        if (left ^ result) & (right ^ result) & 0x8000 != 0 {
            f |= PV;
        }
        if sum > 0xffff {
            f |= C;
        }
        self.set_flags(f);
        result
    }

    /// SBC HL,rr: like ADC HL,rr, with N set and borrows.
    pub(super) fn sbc16(&mut self, left: u16, right: u16) -> u16 {
        let difference = left as i32 - right as i32 - (self.regs.f & C) as i32;
        let result = difference as u16;
        let mut f = flags16(result) | N;
        if (left ^ right ^ result) & 0x1000 != 0 {
            f |= H;
        }
        if (left ^ right) & (left ^ result) & 0x8000 != 0 {
            f |= PV;
        }
        if difference < 0 {
            f |= C;
        }
        self.set_flags(f);
        result
    }

    /// RLCA, RRCA, RLA, RRA (`y` = 0 to 3): S, Z and P/V are kept.
    pub(super) fn rotate_a(&mut self, y: u8) {
        let a = self.regs.a;
        let carry_in = self.regs.f & C;
        let (result, carry_out) = match y {
            0 => (a.rotate_left(1), a >> 7),
            1 => (a.rotate_right(1), a & 1),
            2 => ((a << 1) | carry_in, a >> 7),
            _ => ((a >> 1) | (carry_in << 7), a & 1),
        };
        self.regs.a = result;
        self.set_flags((self.regs.f & (S | Z | PV)) | (result & (X | Y)) | carry_out);
    }

    pub(super) fn daa(&mut self) {
        let a = self.regs.a;
        let f = self.regs.f;
        let mut correction = 0;
        if f & H != 0 || a & 0x0f > 0x09 {
            correction |= 0x06;
        }
        let carry = f & C != 0 || a > 0x99;
        if carry {
            correction |= 0x60;
        }
        let (result, half) = if f & N != 0 {
            (a.wrapping_sub(correction), f & H != 0 && a & 0x0f < 0x06)
        } else {
            (a.wrapping_add(correction), a & 0x0f > 0x09)
        };
        self.regs.a = result;
        let mut new_f = sz53p(result) | (f & N);
        if half {
            new_f |= H;
        }
        if carry {
            new_f |= C;
        }
        self.set_flags(new_f);
    }

    pub(super) fn cpl(&mut self) {
        self.regs.a = !self.regs.a;
        let kept = self.regs.f & (S | Z | PV | C);
        self.set_flags(kept | H | N | (self.regs.a & (X | Y)));
    }

    /// X and Y of SCF and CCF: from A, ORed with F if the previous
    /// instruction did not change the flags (Q).
    fn scf_ccf_xy(&self) -> u8 {
        ((self.regs.q ^ self.regs.f) | self.regs.a) & (X | Y)
    }

    pub(super) fn scf(&mut self) {
        let f = (self.regs.f & (S | Z | PV)) | C | self.scf_ccf_xy();
        self.set_flags(f);
    }

    pub(super) fn ccf(&mut self) {
        let old_carry = self.regs.f & C;
        let mut f = (self.regs.f & (S | Z | PV)) | self.scf_ccf_xy();
        if old_carry != 0 {
            f |= H;
        } else {
            f |= C;
        }
        self.set_flags(f);
    }
}
