//! Unprefixed opcodes, decoded from their bit fields rather than a table:
//!
//! ```text
//! 7 6 5 4 3 2 1 0
//! x x y y y z z z      p = y >> 1, q = y & 1
//! ```
//!
//! See "Decoding Z80 Opcodes" (z80.info) for the full map.
//!
//! Timing: every opcode fetch is 4 T-states, every memory access 3, every
//! I/O access 4; the extra internal cycles are ticked where the real CPU
//! spends them.

use super::registers::flags::{C, PV, S, Z};
use super::{Cpu, Index};
use crate::Bus;

impl Cpu {
    pub(super) fn execute(&mut self, bus: &mut impl Bus, opcode: u8) {
        let x = opcode >> 6;
        let y = (opcode >> 3) & 7;
        let z = opcode & 7;
        let p = y >> 1;
        let q = y & 1;

        match (x, z) {
            // ---------------------------------------------------------- x = 0
            (0, 0) => match y {
                // NOP
                0 => {}
                // EX AF,AF'
                1 => {
                    let af = self.regs.af();
                    self.regs.set_af(self.regs.af_);
                    self.regs.af_ = af;
                }
                // DJNZ d
                2 => {
                    self.tick(bus, 1);
                    let offset = self.read_imm(bus);
                    self.regs.b = self.regs.b.wrapping_sub(1);
                    if self.regs.b != 0 {
                        self.jump_relative(bus, offset);
                    }
                }
                // JR d
                3 => {
                    let offset = self.read_imm(bus);
                    self.jump_relative(bus, offset);
                }
                // JR cc,d (NZ, Z, NC, C)
                _ => {
                    let offset = self.read_imm(bus);
                    if self.condition(y - 4) {
                        self.jump_relative(bus, offset);
                    }
                }
            },
            (0, 1) => {
                if q == 0 {
                    // LD rr,nn
                    let value = self.read_imm16(bus);
                    self.set_rp(p, value);
                } else {
                    // ADD HL,rr
                    self.tick(bus, 7);
                    let hl = self.hl_reg();
                    self.regs.wz = hl.wrapping_add(1);
                    let result = self.add16(hl, self.rp(p));
                    self.set_hl_reg(result);
                }
            }
            (0, 2) => match (q, p) {
                // LD (BC),A / LD (DE),A
                (0, 0 | 1) => {
                    let address = if p == 0 {
                        self.regs.bc()
                    } else {
                        self.regs.de()
                    };
                    self.write_mem(bus, address, self.regs.a);
                    self.regs.wz = u16::from_be_bytes([self.regs.a, address.wrapping_add(1) as u8]);
                }
                // LD (nn),HL
                (0, 2) => {
                    let address = self.read_imm16(bus);
                    let [high, low] = self.hl_reg().to_be_bytes();
                    self.write_mem(bus, address, low);
                    self.write_mem(bus, address.wrapping_add(1), high);
                    self.regs.wz = address.wrapping_add(1);
                }
                // LD (nn),A
                (0, _) => {
                    let address = self.read_imm16(bus);
                    self.write_mem(bus, address, self.regs.a);
                    self.regs.wz = u16::from_be_bytes([self.regs.a, address.wrapping_add(1) as u8]);
                }
                // LD A,(BC) / LD A,(DE)
                (_, 0 | 1) => {
                    let address = if p == 0 {
                        self.regs.bc()
                    } else {
                        self.regs.de()
                    };
                    self.regs.a = self.read_mem(bus, address);
                    self.regs.wz = address.wrapping_add(1);
                }
                // LD HL,(nn)
                (_, 2) => {
                    let address = self.read_imm16(bus);
                    let low = self.read_mem(bus, address);
                    let high = self.read_mem(bus, address.wrapping_add(1));
                    self.set_hl_reg(u16::from_le_bytes([low, high]));
                    self.regs.wz = address.wrapping_add(1);
                }
                // LD A,(nn)
                _ => {
                    let address = self.read_imm16(bus);
                    self.regs.a = self.read_mem(bus, address);
                    self.regs.wz = address.wrapping_add(1);
                }
            },
            // INC rr / DEC rr: no flags
            (0, 3) => {
                self.tick(bus, 2);
                let value = self.rp(p);
                let value = if q == 0 {
                    value.wrapping_add(1)
                } else {
                    value.wrapping_sub(1)
                };
                self.set_rp(p, value);
            }
            // INC r / DEC r
            (0, 4 | 5) => {
                if y == 6 {
                    let address = self.memory_operand(bus);
                    let value = self.read_mem(bus, address);
                    self.tick(bus, 1);
                    let result = if z == 4 {
                        self.inc8(value)
                    } else {
                        self.dec8(value)
                    };
                    self.write_mem(bus, address, result);
                } else {
                    let value = self.reg(y);
                    let result = if z == 4 {
                        self.inc8(value)
                    } else {
                        self.dec8(value)
                    };
                    self.set_reg(y, result);
                }
            }
            // LD r,n
            (0, 6) => {
                if y == 6 && self.index != Index::Hl {
                    // LD (IX+d),n: the displacement comes before n
                    let offset = self.read_imm(bus);
                    let value = self.read_imm(bus);
                    self.tick(bus, 2);
                    let address = self.indexed_address(offset);
                    self.write_mem(bus, address, value);
                } else if y == 6 {
                    let value = self.read_imm(bus);
                    self.write_mem(bus, self.regs.hl(), value);
                } else {
                    let value = self.read_imm(bus);
                    self.set_reg(y, value);
                }
            }
            (0, _) => match y {
                0..=3 => self.rotate_a(y),
                4 => self.daa(),
                5 => self.cpl(),
                6 => self.scf(),
                _ => self.ccf(),
            },

            // ---------------------------------------------------------- x = 1
            // HALT (in place of LD (HL),(HL))
            (1, 6) if y == 6 => self.halted = true,
            // LD r,r'. With a memory operand, H and L stay H and L even
            // after a prefix: LD H,(IX+d) loads H.
            (1, _) => {
                if z == 6 {
                    let address = self.memory_operand(bus);
                    let value = self.read_mem(bus, address);
                    self.set_reg_plain(y, value);
                } else if y == 6 {
                    let address = self.memory_operand(bus);
                    self.write_mem(bus, address, self.reg_plain(z));
                } else {
                    let value = self.reg(z);
                    self.set_reg(y, value);
                }
            }

            // ---------------------------------------------------------- x = 2
            // ALU A,r
            (2, _) => {
                let value = if z == 6 {
                    let address = self.memory_operand(bus);
                    self.read_mem(bus, address)
                } else {
                    self.reg(z)
                };
                self.alu(y, value);
            }

            // ---------------------------------------------------------- x = 3
            // RET cc
            (3, 0) => {
                self.tick(bus, 1);
                if self.condition(y) {
                    self.ret(bus);
                }
            }
            (3, 1) => match (q, p) {
                // POP rr (BC, DE, HL, AF)
                (0, _) => {
                    let value = self.pop(bus);
                    self.set_rp2(p, value);
                }
                // RET
                (_, 0) => self.ret(bus),
                // EXX
                (_, 1) => {
                    let (bc, de, hl) = (self.regs.bc(), self.regs.de(), self.regs.hl());
                    self.regs.set_bc(self.regs.bc_);
                    self.regs.set_de(self.regs.de_);
                    self.regs.set_hl(self.regs.hl_);
                    (self.regs.bc_, self.regs.de_, self.regs.hl_) = (bc, de, hl);
                }
                // JP (HL)
                (_, 2) => self.regs.pc = self.hl_reg(),
                // LD SP,HL
                _ => {
                    self.tick(bus, 2);
                    self.regs.sp = self.hl_reg();
                }
            },
            // JP cc,nn: WZ is loaded even when the jump is not taken
            (3, 2) => {
                let address = self.read_imm16(bus);
                self.regs.wz = address;
                if self.condition(y) {
                    self.regs.pc = address;
                }
            }
            (3, 3) => match y {
                // JP nn
                0 => {
                    let address = self.read_imm16(bus);
                    self.regs.wz = address;
                    self.regs.pc = address;
                }
                // CB prefix
                1 => self.execute_cb(bus),
                // OUT (n),A
                2 => {
                    let n = self.read_imm(bus);
                    let a = self.regs.a;
                    self.io_write(bus, u16::from_be_bytes([a, n]), a);
                    self.regs.wz = u16::from_be_bytes([a, n.wrapping_add(1)]);
                }
                // IN A,(n): no flags
                3 => {
                    let n = self.read_imm(bus);
                    let port = u16::from_be_bytes([self.regs.a, n]);
                    self.regs.a = self.io_read(bus, port);
                    self.regs.wz = port.wrapping_add(1);
                }
                // EX (SP),HL
                4 => {
                    let sp = self.regs.sp;
                    let low = self.read_mem(bus, sp);
                    let high = self.read_mem(bus, sp.wrapping_add(1));
                    self.tick(bus, 1);
                    let [h, l] = self.hl_reg().to_be_bytes();
                    self.write_mem(bus, sp.wrapping_add(1), h);
                    self.write_mem(bus, sp, l);
                    self.tick(bus, 2);
                    let value = u16::from_le_bytes([low, high]);
                    self.set_hl_reg(value);
                    self.regs.wz = value;
                }
                // EX DE,HL
                5 => {
                    let de = self.regs.de();
                    self.regs.set_de(self.regs.hl());
                    self.regs.set_hl(de);
                }
                // DI
                6 => {
                    self.regs.iff1 = false;
                    self.regs.iff2 = false;
                }
                // EI: no interrupt is accepted before the next instruction
                _ => {
                    self.regs.iff1 = true;
                    self.regs.iff2 = true;
                    self.ei_pending = true;
                }
            },
            // CALL cc,nn: WZ is loaded even when the call is not taken
            (3, 4) => {
                let address = self.read_imm16(bus);
                self.regs.wz = address;
                if self.condition(y) {
                    self.call(bus, address);
                }
            }
            (3, 5) => match (q, p) {
                // PUSH rr (BC, DE, HL, AF)
                (0, _) => {
                    self.tick(bus, 1);
                    self.push(bus, self.rp2(p));
                }
                // CALL nn
                (_, 0) => {
                    let address = self.read_imm16(bus);
                    self.regs.wz = address;
                    self.call(bus, address);
                }
                // DD prefix: IX
                (_, 1) => self.execute_indexed(bus, Index::Ix),
                // ED prefix
                (_, 2) => self.execute_ed(bus),
                // FD prefix: IY
                _ => self.execute_indexed(bus, Index::Iy),
            },
            // ALU A,n
            (3, 6) => {
                let value = self.read_imm(bus);
                self.alu(y, value);
            }
            // RST p
            _ => {
                self.tick(bus, 1);
                self.push(bus, self.regs.pc);
                self.regs.pc = u16::from(y) * 8;
                self.regs.wz = self.regs.pc;
            }
        }
    }

    // ---------------------------------------------------------------- Operands

    /// `r[z]`: B, C, D, E, H, L, (HL), A. After a DD/FD prefix, H and L
    /// stand for the high and low halves of IX/IY (undocumented). (HL) is
    /// handled by the callers, since it costs a memory access.
    pub(super) fn reg(&self, index: u8) -> u8 {
        match (index, self.index) {
            (4, Index::Ix) => (self.regs.ix >> 8) as u8,
            (5, Index::Ix) => self.regs.ix as u8,
            (4, Index::Iy) => (self.regs.iy >> 8) as u8,
            (5, Index::Iy) => self.regs.iy as u8,
            _ => self.reg_plain(index),
        }
    }

    pub(super) fn set_reg(&mut self, index: u8, value: u8) {
        match (index, self.index) {
            (4, Index::Ix) => self.regs.ix = (self.regs.ix & 0x00ff) | (value as u16) << 8,
            (5, Index::Ix) => self.regs.ix = (self.regs.ix & 0xff00) | value as u16,
            (4, Index::Iy) => self.regs.iy = (self.regs.iy & 0x00ff) | (value as u16) << 8,
            (5, Index::Iy) => self.regs.iy = (self.regs.iy & 0xff00) | value as u16,
            _ => self.set_reg_plain(index, value),
        }
    }

    /// `r[z]` ignoring any prefix: H and L are always H and L.
    pub(super) fn reg_plain(&self, index: u8) -> u8 {
        match index {
            0 => self.regs.b,
            1 => self.regs.c,
            2 => self.regs.d,
            3 => self.regs.e,
            4 => self.regs.h,
            5 => self.regs.l,
            7 => self.regs.a,
            _ => unreachable!("(HL) is not a register"),
        }
    }

    pub(super) fn set_reg_plain(&mut self, index: u8, value: u8) {
        match index {
            0 => self.regs.b = value,
            1 => self.regs.c = value,
            2 => self.regs.d = value,
            3 => self.regs.e = value,
            4 => self.regs.h = value,
            5 => self.regs.l = value,
            7 => self.regs.a = value,
            _ => unreachable!("(HL) is not a register"),
        }
    }

    /// `rp[p]`: BC, DE, HL, SP.
    pub(super) fn rp(&self, index: u8) -> u16 {
        match index {
            0 => self.regs.bc(),
            1 => self.regs.de(),
            2 => self.hl_reg(),
            _ => self.regs.sp,
        }
    }

    pub(super) fn set_rp(&mut self, index: u8, value: u16) {
        match index {
            0 => self.regs.set_bc(value),
            1 => self.regs.set_de(value),
            2 => self.set_hl_reg(value),
            _ => self.regs.sp = value,
        }
    }

    /// `rp2[p]`: BC, DE, HL, AF (PUSH and POP).
    fn rp2(&self, index: u8) -> u16 {
        if index == 3 {
            self.regs.af()
        } else {
            self.rp(index)
        }
    }

    fn set_rp2(&mut self, index: u8, value: u16) {
        if index == 3 {
            self.regs.set_af(value);
        } else {
            self.set_rp(index, value);
        }
    }

    /// `cc[y]`: NZ, Z, NC, C, PO, PE, P, M.
    fn condition(&self, index: u8) -> bool {
        let f = self.regs.f;
        match index {
            0 => f & Z == 0,
            1 => f & Z != 0,
            2 => f & C == 0,
            3 => f & C != 0,
            4 => f & PV == 0,
            5 => f & PV != 0,
            6 => f & S == 0,
            _ => f & S != 0,
        }
    }

    // ---------------------------------------------------------------- Control flow

    /// Taken relative jump: 5 internal T-states.
    fn jump_relative(&mut self, bus: &mut impl Bus, offset: u8) {
        self.tick(bus, 5);
        self.regs.pc = self.regs.pc.wrapping_add(offset as i8 as u16);
        self.regs.wz = self.regs.pc;
    }

    fn call(&mut self, bus: &mut impl Bus, address: u16) {
        self.tick(bus, 1);
        self.push(bus, self.regs.pc);
        self.regs.pc = address;
    }

    pub(super) fn ret(&mut self, bus: &mut impl Bus) {
        self.regs.pc = self.pop(bus);
        self.regs.wz = self.regs.pc;
    }
}
