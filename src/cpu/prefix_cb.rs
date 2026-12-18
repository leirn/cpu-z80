//! CB prefix: rotations and shifts, BIT, RES, SET, on `r[z]`.
//!
//! ```text
//! CB  x x y y y z z z
//!     x = 0: rot[y] r[z]   RLC RRC RL RR SLA SRA SLL SRL
//!     x = 1: BIT y,r[z]
//!     x = 2: RES y,r[z]
//!     x = 3: SET y,r[z]
//! ```
//!
//! Timing: 8 T-states on a register (two M1 cycles), 15 on (HL) (read,
//! 1 internal T-state, write), 12 for BIT y,(HL) (no write).

use super::Cpu;
use super::alu::sz53p;
use super::registers::flags::{C, H, PV, S, X, Y, Z};
use crate::Bus;

impl Cpu {
    pub(super) fn execute_cb(&mut self, bus: &mut impl Bus) {
        let opcode = self.fetch_opcode(bus);
        let x = opcode >> 6;
        let y = (opcode >> 3) & 7;
        let z = opcode & 7;

        if z == 6 {
            let address = self.regs.hl();
            let value = self.read_mem(bus, address);
            self.tick(bus, 1);
            if x == 1 {
                // BIT y,(HL): X and Y come from the high byte of WZ
                self.bit(y, value, (self.regs.wz >> 8) as u8);
                return;
            }
            let result = self.cb_operation(x, y, value);
            self.write_mem(bus, address, result);
        } else {
            let value = self.reg(z);
            if x == 1 {
                // BIT y,r: X and Y come from the register
                self.bit(y, value, value);
                return;
            }
            let result = self.cb_operation(x, y, value);
            self.set_reg(z, result);
        }
    }

    /// DDCB d op / FDCB d op: the displacement comes before the opcode,
    /// which is read as data (no M1, R not incremented). The operation is
    /// always on (IX+d); for z != 6 the result is also copied into r[z]
    /// (undocumented). 23 T-states, 20 for BIT.
    pub(super) fn execute_indexed_cb(&mut self, bus: &mut impl Bus) {
        let offset = self.read_imm(bus);
        let opcode = self.read_imm(bus);
        self.tick(bus, 2);
        let x = opcode >> 6;
        let y = (opcode >> 3) & 7;
        let z = opcode & 7;

        let address = self.indexed_address(offset);
        let value = self.read_mem(bus, address);
        self.tick(bus, 1);
        if x == 1 {
            // BIT y,(IX+d): X and Y come from the high byte of IX+d
            self.bit(y, value, (address >> 8) as u8);
            return;
        }
        let result = self.cb_operation(x, y, value);
        self.write_mem(bus, address, result);
        if z != 6 {
            self.set_reg_plain(z, result);
        }
    }

    /// Rotation/shift, RES or SET (`x` = 0, 2, 3) of `value`.
    fn cb_operation(&mut self, x: u8, y: u8, value: u8) -> u8 {
        match x {
            0 => self.rotate_shift(y, value),
            2 => value & !(1 << y),
            _ => value | (1 << y),
        }
    }

    /// `rot[y]`: RLC, RRC, RL, RR, SLA, SRA, SLL (undocumented: shifts a 1
    /// in), SRL. S, Z, P/V (parity), X and Y from the result; H and N clear.
    pub(super) fn rotate_shift(&mut self, y: u8, value: u8) -> u8 {
        let carry_in = self.regs.f & C;
        let (result, carry_out) = match y {
            0 => (value.rotate_left(1), value >> 7),
            1 => (value.rotate_right(1), value & 1),
            2 => ((value << 1) | carry_in, value >> 7),
            3 => ((value >> 1) | (carry_in << 7), value & 1),
            4 => (value << 1, value >> 7),
            5 => ((value >> 1) | (value & 0x80), value & 1),
            6 => ((value << 1) | 1, value >> 7),
            _ => (value >> 1, value & 1),
        };
        self.set_flags(sz53p(result) | carry_out);
        result
    }

    /// BIT y: Z and P/V set when the bit is 0, S when bit 7 is tested and
    /// set, H set, N clear, C kept. X and Y come from `xy_source`.
    pub(super) fn bit(&mut self, y: u8, value: u8, xy_source: u8) {
        let tested = value & (1 << y);
        let mut f = (self.regs.f & C) | H | (xy_source & (X | Y));
        if tested == 0 {
            f |= Z | PV;
        }
        if tested & 0x80 != 0 {
            f |= S;
        }
        self.set_flags(f);
    }
}
