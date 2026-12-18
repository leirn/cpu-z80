use crate::Bus;

mod alu;
mod decode;
mod prefix_cb;
mod prefix_ed;
mod registers;

pub use registers::{Registers, flags};

/// Which register stands for HL in the current instruction: HL, or IX/IY
/// after a DD/FD prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Index {
    #[default]
    Hl,
    Ix,
    Iy,
}

/// Z80 core.
#[derive(Debug, Clone, Default)]
pub struct Cpu {
    pub regs: Registers,
    pub halted: bool,
    t_states: u64,
    int_line: bool,
    nmi_pending: bool,
    ei_pending: bool,
    /// Set when the current instruction changes F, to update Q.
    flags_written: bool,
    /// HL, IX or IY for the current instruction.
    index: Index,
    /// Set by LD A,I / LD A,R, to update P.
    ld_a_ir: bool,
}

impl Cpu {
    pub fn new() -> Self {
        let mut cpu = Self::default();
        cpu.reset();
        cpu
    }

    /// Total T-states executed since creation.
    pub fn t_states(&self) -> u64 {
        self.t_states
    }

    /// Hardware reset. AF and SP are not reset on a real Z80; they are set
    /// to 0xFFFF here, which is what they usually read after power-on.
    pub fn reset(&mut self) {
        self.regs.pc = 0;
        self.regs.i = 0;
        self.regs.r = 0;
        self.regs.iff1 = false;
        self.regs.iff2 = false;
        self.regs.im = 0;
        self.regs.set_af(0xffff);
        self.regs.sp = 0xffff;
        self.halted = false;
        self.ei_pending = false;
    }

    /// Level-triggered /INT line.
    pub fn set_int(&mut self, asserted: bool) {
        self.int_line = asserted;
    }

    /// Edge-triggered /NMI.
    pub fn trigger_nmi(&mut self) {
        self.nmi_pending = true;
    }

    /// Executes one instruction (or one interrupt response) and returns the
    /// number of T-states consumed.
    pub fn step(&mut self, bus: &mut impl Bus) -> u32 {
        let start = self.t_states;
        self.flags_written = false;
        self.ld_a_ir = false;
        // No interrupt is accepted right after EI.
        let ei_shadow = core::mem::take(&mut self.ei_pending);
        if self.nmi_pending {
            self.nmi_pending = false;
            self.nmi(bus);
        } else if self.int_line && self.regs.iff1 && !ei_shadow {
            self.int(bus);
        } else if self.halted {
            // HALT: keeps fetching (and discarding) the next opcode.
            self.tick(bus, 4);
            bus.read(self.regs.pc);
            self.inc_r();
        } else {
            let opcode = self.fetch_opcode(bus);
            self.execute(bus, opcode);
        }
        self.regs.q = if self.flags_written { self.regs.f } else { 0 };
        self.regs.p = self.ld_a_ir;
        (self.t_states - start) as u32
    }

    /// NMI response: 11 T-states, jumps to 0x0066.
    fn nmi(&mut self, bus: &mut impl Bus) {
        self.halted = false;
        self.regs.iff1 = false;
        self.inc_r();
        self.tick(bus, 5);
        self.push(bus, self.regs.pc);
        self.regs.pc = 0x0066;
        self.regs.wz = self.regs.pc;
    }

    /// Maskable interrupt response.
    fn int(&mut self, bus: &mut impl Bus) {
        // NMOS bug: right after LD A,I / LD A,R, P/V (which holds IFF2) is
        // cleared, as if IFF2 had been read after the acknowledge.
        if self.regs.p {
            self.regs.f &= !flags::PV;
        }
        self.halted = false;
        self.regs.iff1 = false;
        self.regs.iff2 = false;
        self.inc_r();
        // Interrupt acknowledge cycle: M1 with two wait states.
        self.tick(bus, 6);
        let data = bus.interrupt_ack();
        match self.regs.im {
            // 13 T-states: RST 38h.
            1 => self.rst(bus, 0x38),
            // 19 T-states: vector table at I:data.
            2 => {
                self.tick(bus, 1);
                self.push(bus, self.regs.pc);
                let address = u16::from_be_bytes([self.regs.i, data]);
                let low = self.read_mem(bus, address);
                let high = self.read_mem(bus, address.wrapping_add(1));
                self.regs.pc = u16::from_le_bytes([low, high]);
                self.regs.wz = self.regs.pc;
            }
            // IM 0: the device puts an instruction on the data bus, almost
            // always an RST (13 T-states; 0xFF from a floating bus is
            // RST 38h). Other single-byte instructions are executed as is;
            // the operands of a multi-byte one would be read from memory,
            // not from the device.
            _ if data & 0xc7 == 0xc7 => self.rst(bus, data & 0x38),
            _ => self.execute(bus, data),
        }
    }

    /// Push PC and jump to `address`, with the internal T-state of RST.
    fn rst(&mut self, bus: &mut impl Bus, address: u8) {
        self.tick(bus, 1);
        self.push(bus, self.regs.pc);
        self.regs.pc = u16::from(address);
        self.regs.wz = self.regs.pc;
    }

    /// After a DD or FD prefix: the next opcode uses IX or IY in place of
    /// HL. Another DD/FD replaces the previous prefix, ED ignores it, CB
    /// starts a DDCB/FDCB instruction.
    fn execute_indexed(&mut self, bus: &mut impl Bus, mut index: Index) {
        // The prefix behaves as an instruction that leaves F alone: Q is
        // cleared before the next opcode (seen by SCF/CCF).
        self.regs.q = 0;
        loop {
            let opcode = self.fetch_opcode(bus);
            match opcode {
                0xdd => index = Index::Ix,
                0xfd => index = Index::Iy,
                0xed => {
                    self.execute_ed(bus);
                    break;
                }
                _ => {
                    self.index = index;
                    if opcode == 0xcb {
                        self.execute_indexed_cb(bus);
                    } else {
                        self.execute(bus, opcode);
                    }
                    self.index = Index::Hl;
                    break;
                }
            }
        }
    }

    /// HL, IX or IY, depending on the prefix.
    fn hl_reg(&self) -> u16 {
        match self.index {
            Index::Hl => self.regs.hl(),
            Index::Ix => self.regs.ix,
            Index::Iy => self.regs.iy,
        }
    }

    fn set_hl_reg(&mut self, value: u16) {
        match self.index {
            Index::Hl => self.regs.set_hl(value),
            Index::Ix => self.regs.ix = value,
            Index::Iy => self.regs.iy = value,
        }
    }

    /// Address of the `(HL)` operand: HL, or `(IX+d)` / `(IY+d)` after a
    /// prefix, which reads the displacement and takes 5 internal T-states.
    fn memory_operand(&mut self, bus: &mut impl Bus) -> u16 {
        if self.index == Index::Hl {
            return self.regs.hl();
        }
        let offset = self.read_imm(bus);
        self.tick(bus, 5);
        self.indexed_address(offset)
    }

    /// IX+d or IY+d, also loaded into WZ.
    fn indexed_address(&mut self, offset: u8) -> u16 {
        let address = self.hl_reg().wrapping_add(offset as i8 as u16);
        self.regs.wz = address;
        address
    }

    // ---------------------------------------------------------------- Bus cycles

    fn tick(&mut self, bus: &mut impl Bus, t_states: u32) {
        self.t_states += u64::from(t_states);
        bus.tick(t_states);
    }

    /// M1 cycle: 4 T-states, increments R.
    fn fetch_opcode(&mut self, bus: &mut impl Bus) -> u8 {
        self.tick(bus, 4);
        let opcode = bus.read(self.regs.pc);
        self.regs.pc = self.regs.pc.wrapping_add(1);
        self.inc_r();
        opcode
    }

    fn read_mem(&mut self, bus: &mut impl Bus, address: u16) -> u8 {
        self.tick(bus, 3);
        bus.read(address)
    }

    fn write_mem(&mut self, bus: &mut impl Bus, address: u16, value: u8) {
        self.tick(bus, 3);
        bus.write(address, value);
    }

    fn io_read(&mut self, bus: &mut impl Bus, port: u16) -> u8 {
        self.tick(bus, 4);
        bus.io_read(port)
    }

    fn io_write(&mut self, bus: &mut impl Bus, port: u16, value: u8) {
        self.tick(bus, 4);
        bus.io_write(port, value);
    }

    fn read_imm(&mut self, bus: &mut impl Bus) -> u8 {
        let value = self.read_mem(bus, self.regs.pc);
        self.regs.pc = self.regs.pc.wrapping_add(1);
        value
    }

    fn read_imm16(&mut self, bus: &mut impl Bus) -> u16 {
        let low = self.read_imm(bus);
        let high = self.read_imm(bus);
        u16::from_le_bytes([low, high])
    }

    fn push(&mut self, bus: &mut impl Bus, value: u16) {
        let [high, low] = value.to_be_bytes();
        self.regs.sp = self.regs.sp.wrapping_sub(1);
        self.write_mem(bus, self.regs.sp, high);
        self.regs.sp = self.regs.sp.wrapping_sub(1);
        self.write_mem(bus, self.regs.sp, low);
    }

    fn pop(&mut self, bus: &mut impl Bus) -> u16 {
        let low = self.read_mem(bus, self.regs.sp);
        self.regs.sp = self.regs.sp.wrapping_add(1);
        let high = self.read_mem(bus, self.regs.sp);
        self.regs.sp = self.regs.sp.wrapping_add(1);
        u16::from_le_bytes([low, high])
    }

    /// R counts M1 cycles on its low 7 bits; bit 7 is kept.
    fn inc_r(&mut self) {
        self.regs.r = (self.regs.r & 0x80) | (self.regs.r.wrapping_add(1) & 0x7f);
    }
}

impl<B: Bus> cpu_bus::Cpu<B> for Cpu {
    fn reset(&mut self, _bus: &mut B) {
        Cpu::reset(self);
    }

    fn step(&mut self, bus: &mut B) -> u32 {
        Cpu::step(self, bus)
    }

    fn cycles(&self) -> u64 {
        self.t_states
    }
}
