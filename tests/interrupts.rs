//! Interrupt behaviour, which the per-instruction suites do not cover:
//! IFF1 masking, the EI delay, IM 0/1/2, NMI and RETN, HALT, priorities and
//! the LD A,I parity bug.

use cpu_z80::cpu_bus::{Bus8, IoBus};
use cpu_z80::{Bus, Cpu, flags};

const NOP: u8 = 0x00;
const EI: u8 = 0xfb;
const HALT: u8 = 0x76;

struct TestBus {
    ram: Vec<u8>,
    /// Byte put on the data bus during an interrupt acknowledge
    ack_data: u8,
    acks: u32,
}

impl Bus8 for TestBus {
    fn read(&mut self, addr: u16) -> u8 {
        self.ram[addr as usize]
    }

    fn write(&mut self, addr: u16, value: u8) {
        self.ram[addr as usize] = value;
    }
}

impl IoBus for TestBus {
    fn io_read(&mut self, _port: u16) -> u8 {
        0xff
    }

    fn io_write(&mut self, _port: u16, _value: u8) {}
}

impl Bus for TestBus {
    fn interrupt_ack(&mut self) -> u8 {
        self.acks += 1;
        self.ack_data
    }
}

/// Program at 0x0000, SP at 0x8000, interrupts enabled in IM 1.
fn machine(program: &[u8]) -> (Cpu, TestBus) {
    let mut ram = vec![NOP; 0x10000];
    ram[..program.len()].copy_from_slice(program);
    let bus = TestBus {
        ram,
        ack_data: 0xff,
        acks: 0,
    };
    let mut cpu = Cpu::new();
    cpu.regs.sp = 0x8000;
    cpu.regs.iff1 = true;
    cpu.regs.iff2 = true;
    cpu.regs.im = 1;
    (cpu, bus)
}

/// Return address pushed by the last interrupt (SP was 0x8000).
fn pushed_pc(bus: &TestBus) -> u16 {
    u16::from_le_bytes([bus.ram[0x7ffe], bus.ram[0x7fff]])
}

#[test]
fn int_is_masked_by_iff1() {
    let (mut cpu, mut bus) = machine(&[NOP]);
    cpu.regs.iff1 = false;
    cpu.set_int(true);
    assert_eq!(cpu.step(&mut bus), 4);
    assert_eq!(cpu.regs.pc, 1);
    assert_eq!(bus.acks, 0);
}

#[test]
fn im1_calls_0038_and_disables_interrupts() {
    let (mut cpu, mut bus) = machine(&[NOP]);
    cpu.set_int(true);
    let r = cpu.regs.r;
    assert_eq!(cpu.step(&mut bus), 13);
    assert_eq!(cpu.regs.pc, 0x0038);
    assert_eq!(pushed_pc(&bus), 0x0000);
    assert!(!cpu.regs.iff1 && !cpu.regs.iff2);
    assert_eq!(
        cpu.regs.r,
        r.wrapping_add(1) & 0x7f,
        "the acknowledge is an M1"
    );
    assert_eq!(cpu.regs.wz, 0x0038);
}

#[test]
fn ei_lets_one_more_instruction_run() {
    let (mut cpu, mut bus) = machine(&[EI, NOP, NOP]);
    cpu.regs.iff1 = false;
    cpu.regs.iff2 = false;
    cpu.set_int(true);
    cpu.step(&mut bus); // EI
    cpu.step(&mut bus); // NOP: still no interrupt
    assert_eq!(cpu.regs.pc, 2);
    cpu.step(&mut bus);
    assert_eq!(cpu.regs.pc, 0x0038);
    assert_eq!(pushed_pc(&bus), 0x0002);
}

#[test]
fn consecutive_eis_keep_interrupts_held() {
    let (mut cpu, mut bus) = machine(&[EI, EI, EI, NOP]);
    cpu.set_int(true);
    cpu.regs.iff1 = false;
    for _ in 0..3 {
        cpu.step(&mut bus);
    }
    assert_eq!(cpu.regs.pc, 3, "no interrupt between the EIs");
    cpu.step(&mut bus); // NOP after the last EI
    cpu.step(&mut bus);
    assert_eq!(cpu.regs.pc, 0x0038);
    assert_eq!(pushed_pc(&bus), 0x0004);
}

#[test]
fn im2_reads_the_vector_table() {
    let (mut cpu, mut bus) = machine(&[NOP]);
    cpu.regs.im = 2;
    cpu.regs.i = 0x80;
    bus.ack_data = 0x10;
    bus.ram[0x8010] = 0x34;
    bus.ram[0x8011] = 0x12;
    cpu.set_int(true);
    assert_eq!(cpu.step(&mut bus), 19);
    assert_eq!(cpu.regs.pc, 0x1234);
    assert_eq!(pushed_pc(&bus), 0x0000);
}

#[test]
fn im0_executes_the_rst_put_on_the_bus() {
    let (mut cpu, mut bus) = machine(&[NOP]);
    cpu.regs.im = 0;
    bus.ack_data = 0xcf; // RST 08h
    cpu.set_int(true);
    assert_eq!(cpu.step(&mut bus), 13);
    assert_eq!(cpu.regs.pc, 0x0008);
    assert_eq!(pushed_pc(&bus), 0x0000);
}

#[test]
fn im0_with_a_floating_bus_is_rst_38() {
    let (mut cpu, mut bus) = machine(&[NOP]);
    cpu.regs.im = 0;
    bus.ack_data = 0xff;
    cpu.set_int(true);
    cpu.step(&mut bus);
    assert_eq!(cpu.regs.pc, 0x0038);
}

#[test]
fn nmi_ignores_iff1_and_retn_restores_it() {
    // At 0x0066: RETN
    let (mut cpu, mut bus) = machine(&[NOP]);
    bus.ram[0x0066] = 0xed;
    bus.ram[0x0067] = 0x45;
    cpu.regs.iff1 = false;
    cpu.regs.iff2 = true;
    cpu.trigger_nmi();
    assert_eq!(cpu.step(&mut bus), 11);
    assert_eq!(cpu.regs.pc, 0x0066);
    assert!(!cpu.regs.iff1);
    assert!(cpu.regs.iff2, "NMI keeps IFF2");
    cpu.step(&mut bus); // RETN
    assert_eq!(cpu.regs.pc, 0x0000);
    assert!(cpu.regs.iff1, "RETN copies IFF2 into IFF1");
}

#[test]
fn nmi_wins_over_int() {
    let (mut cpu, mut bus) = machine(&[NOP]);
    cpu.set_int(true);
    cpu.trigger_nmi();
    cpu.step(&mut bus);
    assert_eq!(cpu.regs.pc, 0x0066);
    assert_eq!(bus.acks, 0);
    // The NMI handler runs with IFF1 clear: INT waits
    cpu.step(&mut bus);
    assert_eq!(cpu.regs.pc, 0x0067);
}

#[test]
fn nmi_is_taken_right_after_ei() {
    let (mut cpu, mut bus) = machine(&[EI, NOP]);
    cpu.regs.iff1 = false;
    cpu.step(&mut bus);
    cpu.trigger_nmi();
    cpu.step(&mut bus);
    assert_eq!(cpu.regs.pc, 0x0066, "the EI delay only holds INT");
}

#[test]
fn halt_repeats_until_an_interrupt() {
    let (mut cpu, mut bus) = machine(&[HALT, NOP]);
    cpu.step(&mut bus);
    assert!(cpu.halted);
    let r = cpu.regs.r;
    assert_eq!(cpu.step(&mut bus), 4, "a NOP-like M1 cycle");
    assert_eq!(cpu.regs.pc, 1);
    assert_eq!(cpu.regs.r, r.wrapping_add(1) & 0x7f);
    cpu.set_int(true);
    cpu.step(&mut bus);
    assert!(!cpu.halted);
    assert_eq!(cpu.regs.pc, 0x0038);
    assert_eq!(pushed_pc(&bus), 0x0001, "returns after the HALT");
}

#[test]
fn halt_is_left_by_nmi_even_with_interrupts_disabled() {
    let (mut cpu, mut bus) = machine(&[HALT]);
    cpu.regs.iff1 = false;
    cpu.step(&mut bus);
    cpu.set_int(true);
    cpu.step(&mut bus);
    assert!(cpu.halted, "INT is masked");
    cpu.trigger_nmi();
    cpu.step(&mut bus);
    assert!(!cpu.halted);
    assert_eq!(cpu.regs.pc, 0x0066);
}

#[test]
fn interrupt_right_after_ld_a_i_clears_parity() {
    // LD A,I with IFF2 set: P/V = 1, unless an INT is accepted right after
    for (accepted, expected_pv) in [(false, true), (true, false)] {
        let (mut cpu, mut bus) = machine(&[0xed, 0x57, NOP]);
        cpu.step(&mut bus);
        assert_ne!(cpu.regs.f & flags::PV, 0);
        assert!(cpu.regs.p);
        cpu.set_int(accepted);
        cpu.step(&mut bus);
        assert_eq!(cpu.regs.f & flags::PV != 0, expected_pv);
    }
}
