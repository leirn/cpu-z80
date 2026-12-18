use crate::Bus;

/// Flag register (F) bits.
pub mod flags {
    pub const C: u8 = 1 << 0;
    pub const N: u8 = 1 << 1;
    pub const PV: u8 = 1 << 2;
    /// Undocumented copy of bit 3 of the result.
    pub const X: u8 = 1 << 3;
    pub const H: u8 = 1 << 4;
    /// Undocumented copy of bit 5 of the result.
    pub const Y: u8 = 1 << 5;
    pub const Z: u8 = 1 << 6;
    pub const S: u8 = 1 << 7;
}

/// Programmer-visible registers, plus the internal WZ (MEMPTR) register.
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
    pub wz: u16,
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
        self.regs.set_af(0xFFFF);
        self.regs.sp = 0xFFFF;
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
        (self.t_states - start) as u32
    }

    fn execute(&mut self, bus: &mut impl Bus, opcode: u8) {
        match opcode {
            // NOP
            0x00 => {}
            // EX AF,AF'
            0x08 => {
                let af = self.regs.af();
                self.regs.set_af(self.regs.af_);
                self.regs.af_ = af;
            }
            // LD A,n
            0x3E => self.regs.a = self.read_imm(bus),
            // HALT
            0x76 => self.halted = true,
            // DI
            0xF3 => {
                self.regs.iff1 = false;
                self.regs.iff2 = false;
            }
            // EI
            0xFB => {
                self.regs.iff1 = true;
                self.regs.iff2 = true;
                self.ei_pending = true;
            }
            // TODO: CB, DD, ED and FD prefixes.
            _ => unimplemented!(
                "Z80 opcode {opcode:#04x} at {:#06x}",
                self.regs.pc.wrapping_sub(1)
            ),
        }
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
        self.halted = false;
        self.regs.iff1 = false;
        self.regs.iff2 = false;
        self.inc_r();
        // Interrupt acknowledge cycle: M1 with two wait states.
        self.tick(bus, 7);
        let data = bus.interrupt_ack();
        match self.regs.im {
            // 13 T-states: RST 38h.
            1 => {
                self.push(bus, self.regs.pc);
                self.regs.pc = 0x0038;
            }
            // 19 T-states: vector table at I:data.
            2 => {
                self.push(bus, self.regs.pc);
                let addr = u16::from_be_bytes([self.regs.i, data]);
                let lo = self.read_mem(bus, addr);
                let hi = self.read_mem(bus, addr.wrapping_add(1));
                self.regs.pc = u16::from_le_bytes([lo, hi]);
            }
            // TODO: IM 0 executes the instruction put on the bus.
            _ => unimplemented!("IM 0 (data bus {data:#04x})"),
        }
        self.regs.wz = self.regs.pc;
    }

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

    fn read_mem(&mut self, bus: &mut impl Bus, addr: u16) -> u8 {
        self.tick(bus, 3);
        bus.read(addr)
    }

    fn write_mem(&mut self, bus: &mut impl Bus, addr: u16, value: u8) {
        self.tick(bus, 3);
        bus.write(addr, value);
    }

    fn read_imm(&mut self, bus: &mut impl Bus) -> u8 {
        let value = self.read_mem(bus, self.regs.pc);
        self.regs.pc = self.regs.pc.wrapping_add(1);
        value
    }

    fn push(&mut self, bus: &mut impl Bus, value: u16) {
        let [hi, lo] = value.to_be_bytes();
        self.regs.sp = self.regs.sp.wrapping_sub(1);
        self.write_mem(bus, self.regs.sp, hi);
        self.regs.sp = self.regs.sp.wrapping_sub(1);
        self.write_mem(bus, self.regs.sp, lo);
    }

    /// R counts M1 cycles on its low 7 bits; bit 7 is kept.
    fn inc_r(&mut self) {
        self.regs.r = (self.regs.r & 0x80) | (self.regs.r.wrapping_add(1) & 0x7F);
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
