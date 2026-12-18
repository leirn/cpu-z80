//! ED prefix: 16-bit arithmetic, I/O through (C), block instructions,
//! interrupt modes, RETI/RETN, I and R registers, RRD/RLD.
//!
//! ```text
//! ED  x x y y y z z z
//!     x = 1: IN/OUT (C), SBC/ADC HL, LD (nn)/rr, NEG, RETN/RETI, IM, LD I/R, RRD/RLD
//!     x = 2, z <= 3, y >= 4: block instructions
//!     anything else: no operation (8 T-states)
//! ```
//!
//! The flags of the block instructions, undocumented ones included, follow
//! "The Undocumented Z80 Documented" and the later findings on repeated
//! instructions (X/Y from PC, adjusted H and P/V for INxR/OTxR).

use super::Cpu;
use super::alu::{sz53, sz53p};
use super::registers::flags::{C, H, N, PV, S, X, Y, Z};
use crate::Bus;

impl Cpu {
    pub(super) fn execute_ed(&mut self, bus: &mut impl Bus) {
        let opcode = self.fetch_opcode(bus);
        let x = opcode >> 6;
        let y = (opcode >> 3) & 7;
        let z = opcode & 7;
        let p = y >> 1;
        let q = y & 1;

        match (x, z) {
            // IN r,(C) / IN (C): flags from the value, C kept
            (1, 0) => {
                let port = self.regs.bc();
                let value = self.io_read(bus, port);
                self.regs.wz = port.wrapping_add(1);
                if y != 6 {
                    self.set_reg(y, value);
                }
                self.set_flags(sz53p(value) | (self.regs.f & C));
            }
            // OUT (C),r / OUT (C),0
            (1, 1) => {
                let port = self.regs.bc();
                let value = if y == 6 { 0 } else { self.reg(y) };
                self.io_write(bus, port, value);
                self.regs.wz = port.wrapping_add(1);
            }
            // SBC HL,rr / ADC HL,rr
            (1, 2) => {
                self.tick(bus, 7);
                let hl = self.regs.hl();
                self.regs.wz = hl.wrapping_add(1);
                let value = self.rp(p);
                let result = if q == 0 {
                    self.sbc16(hl, value)
                } else {
                    self.adc16(hl, value)
                };
                self.regs.set_hl(result);
            }
            // LD (nn),rr / LD rr,(nn)
            (1, 3) => {
                let address = self.read_imm16(bus);
                if q == 0 {
                    let [high, low] = self.rp(p).to_be_bytes();
                    self.write_mem(bus, address, low);
                    self.write_mem(bus, address.wrapping_add(1), high);
                } else {
                    let low = self.read_mem(bus, address);
                    let high = self.read_mem(bus, address.wrapping_add(1));
                    self.set_rp(p, u16::from_le_bytes([low, high]));
                }
                self.regs.wz = address.wrapping_add(1);
            }
            // NEG (and its undocumented copies)
            (1, 4) => {
                let a = self.regs.a;
                self.regs.a = 0;
                self.regs.a = self.sub8(a, false);
            }
            // RETN / RETI (and copies): both restore IFF1 from IFF2
            (1, 5) => {
                self.regs.iff1 = self.regs.iff2;
                self.ret(bus);
            }
            // IM 0, 0/1, 1, 2 (and copies)
            (1, 6) => self.regs.im = [0, 0, 1, 2][(y & 3) as usize],
            (1, _) => match y {
                // LD I,A / LD R,A
                0 => {
                    self.tick(bus, 1);
                    self.regs.i = self.regs.a;
                }
                1 => {
                    self.tick(bus, 1);
                    self.regs.r = self.regs.a;
                }
                // LD A,I / LD A,R: P/V is IFF2
                2 | 3 => {
                    self.tick(bus, 1);
                    self.ld_a_ir = true;
                    self.regs.a = if y == 2 { self.regs.i } else { self.regs.r };
                    let mut f = sz53(self.regs.a) | (self.regs.f & C);
                    if self.regs.iff2 {
                        f |= PV;
                    }
                    self.set_flags(f);
                }
                // RRD / RLD
                4 | 5 => {
                    let address = self.regs.hl();
                    let value = self.read_mem(bus, address);
                    self.tick(bus, 4);
                    let a = self.regs.a;
                    let (memory, accumulator) = if y == 4 {
                        ((a << 4) | (value >> 4), (a & 0xf0) | (value & 0x0f))
                    } else {
                        ((value << 4) | (a & 0x0f), (a & 0xf0) | (value >> 4))
                    };
                    self.write_mem(bus, address, memory);
                    self.regs.a = accumulator;
                    self.regs.wz = address.wrapping_add(1);
                    self.set_flags(sz53p(accumulator) | (self.regs.f & C));
                }
                // Undocumented: no operation
                _ => {}
            },
            // Block instructions: LDI/LDD/LDIR/LDDR, CPI..., INI..., OUTI...
            (2, 0..=3) if y >= 4 => {
                let decrement = y & 1 != 0;
                let repeat = y & 2 != 0;
                match z {
                    0 => self.block_load(bus, decrement, repeat),
                    1 => self.block_compare(bus, decrement, repeat),
                    2 => self.block_in(bus, decrement, repeat),
                    _ => self.block_out(bus, decrement, repeat),
                }
            }
            // Undocumented: no operation
            _ => {}
        }
    }

    fn step_hl(&mut self, decrement: bool) {
        let hl = self.regs.hl();
        self.regs.set_hl(if decrement {
            hl.wrapping_sub(1)
        } else {
            hl.wrapping_add(1)
        });
    }

    /// Repeated block instruction going on: PC back on the ED prefix,
    /// 5 more T-states, WZ = PC + 1, and X/Y from bits 11 and 13 of PC.
    fn block_repeat(&mut self, bus: &mut impl Bus) {
        self.tick(bus, 5);
        self.regs.pc = self.regs.pc.wrapping_sub(2);
        self.regs.wz = self.regs.pc.wrapping_add(1);
        let pc_high = (self.regs.pc >> 8) as u8;
        let f = (self.regs.f & !(X | Y)) | (pc_high & (X | Y));
        self.set_flags(f);
    }

    /// LDI, LDD, LDIR, LDDR: 16 T-states, 21 when repeating.
    fn block_load(&mut self, bus: &mut impl Bus, decrement: bool, repeat: bool) {
        let value = self.read_mem(bus, self.regs.hl());
        let de = self.regs.de();
        self.write_mem(bus, de, value);
        self.tick(bus, 2);
        self.step_hl(decrement);
        self.regs.set_de(if decrement {
            de.wrapping_sub(1)
        } else {
            de.wrapping_add(1)
        });
        let bc = self.regs.bc().wrapping_sub(1);
        self.regs.set_bc(bc);

        // X is bit 3 and Y bit 1 of (value + A)
        let n = value.wrapping_add(self.regs.a);
        let mut f = (self.regs.f & (S | Z | C)) | (n & X) | ((n << 4) & Y);
        if bc != 0 {
            f |= PV;
        }
        self.set_flags(f);
        if repeat && bc != 0 {
            self.block_repeat(bus);
        }
    }

    /// CPI, CPD, CPIR, CPDR: 16 T-states, 21 when repeating.
    fn block_compare(&mut self, bus: &mut impl Bus, decrement: bool, repeat: bool) {
        let value = self.read_mem(bus, self.regs.hl());
        self.tick(bus, 5);
        self.step_hl(decrement);
        self.regs.wz = if decrement {
            self.regs.wz.wrapping_sub(1)
        } else {
            self.regs.wz.wrapping_add(1)
        };
        let bc = self.regs.bc().wrapping_sub(1);
        self.regs.set_bc(bc);

        let a = self.regs.a;
        let result = a.wrapping_sub(value);
        let half = (a ^ value ^ result) & 0x10 != 0;
        // X is bit 3 and Y bit 1 of (A - value - H)
        let n = result.wrapping_sub(half as u8);
        let mut f = (self.regs.f & C) | N | (result & S) | (n & X) | ((n << 4) & Y);
        if result == 0 {
            f |= Z;
        }
        if half {
            f |= H;
        }
        if bc != 0 {
            f |= PV;
        }
        self.set_flags(f);
        if repeat && bc != 0 && result != 0 {
            self.block_repeat(bus);
        }
    }

    /// INI, IND, INIR, INDR: 16 T-states, 21 when repeating.
    fn block_in(&mut self, bus: &mut impl Bus, decrement: bool, repeat: bool) {
        self.tick(bus, 1);
        let port = self.regs.bc();
        let value = self.io_read(bus, port);
        self.write_mem(bus, self.regs.hl(), value);
        self.regs.wz = if decrement {
            port.wrapping_sub(1)
        } else {
            port.wrapping_add(1)
        };
        self.regs.b = self.regs.b.wrapping_sub(1);
        self.step_hl(decrement);

        let c = if decrement {
            self.regs.c.wrapping_sub(1)
        } else {
            self.regs.c.wrapping_add(1)
        };
        self.block_io_flags(bus, value, c, repeat);
    }

    /// OUTI, OUTD, OTIR, OTDR: 16 T-states, 21 when repeating.
    fn block_out(&mut self, bus: &mut impl Bus, decrement: bool, repeat: bool) {
        self.tick(bus, 1);
        let value = self.read_mem(bus, self.regs.hl());
        self.regs.b = self.regs.b.wrapping_sub(1);
        let port = self.regs.bc();
        self.io_write(bus, port, value);
        self.regs.wz = if decrement {
            port.wrapping_sub(1)
        } else {
            port.wrapping_add(1)
        };
        self.step_hl(decrement);
        let l = self.regs.l;
        self.block_io_flags(bus, value, l, repeat);
    }

    /// Flags of the I/O block instructions. `k` = value + (C ± 1) for INx,
    /// value + L for OUTx.
    fn block_io_flags(&mut self, bus: &mut impl Bus, value: u8, other: u8, repeat: bool) {
        let b = self.regs.b;
        let k = value as u16 + other as u16;
        let mut f = sz53(b);
        if value & 0x80 != 0 {
            f |= N;
        }
        if k > 0xff {
            f |= H | C;
        }
        if ((k as u8 & 7) ^ b).count_ones().is_multiple_of(2) {
            f |= PV;
        }
        if repeat && b != 0 {
            // While repeating, H and P/V are recomputed from B, as the CPU
            // starts decrementing it again during the extra 5 T-states.
            let even = |v: u8| v.count_ones().is_multiple_of(2);
            let mut flip = |v: u8| {
                if !even(v) {
                    f ^= PV;
                }
            };
            if k > 0xff {
                let (next, half) = if value & 0x80 != 0 {
                    (b.wrapping_sub(1), b & 0x0f == 0x00)
                } else {
                    (b.wrapping_add(1), b & 0x0f == 0x0f)
                };
                flip(next & 7);
                f &= !H;
                if half {
                    f |= H;
                }
            } else {
                flip(b & 7);
            }
            self.set_flags(f);
            self.block_repeat(bus);
        } else {
            self.set_flags(f);
        }
    }
}
