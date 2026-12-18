//! Frank Cringle's Z80 instruction set exercisers, zexdoc (documented flags)
//! and zexall (all flags, undocumented X/Y included)
//! (<https://github.com/agn453/ZEXALL>).
//!
//! They are GPL-2.0, so the binaries are not stored here: run
//! `scripts/fetch-test-data.sh` first, then
//! `cargo test --release --test zex -- --ignored --nocapture`.
//! `ZEX_DIR` overrides the folder of the binaries.
//!
//! Each one runs for a few billion T-states and checks a CRC of the results
//! of every instruction group against a real Z80. They are CP/M programs:
//! this runner provides the two BDOS calls they use (print a character,
//! print a string) and stops when they jump back to 0x0000.

use cpu_z80::cpu_bus::{Bus8, IoBus};
use cpu_z80::{Bus, Cpu};
use std::path::PathBuf;
use std::{env, fs};

/// Programs are loaded at 0x0100, as on CP/M.
const TPA: usize = 0x0100;
/// BDOS entry point, called with the function number in C.
const BDOS: u16 = 0x0005;
/// Stack top, read from 0x0006 by the programs.
const STACK_TOP: u16 = 0xf000;

struct Memory(Vec<u8>);

impl Bus8 for Memory {
    fn read(&mut self, addr: u16) -> u8 {
        self.0[addr as usize]
    }

    fn write(&mut self, addr: u16, value: u8) {
        self.0[addr as usize] = value;
    }
}

impl IoBus for Memory {
    fn io_read(&mut self, _port: u16) -> u8 {
        0xff
    }

    fn io_write(&mut self, _port: u16, _value: u8) {}
}

impl Bus for Memory {}

/// Runs a CP/M program and returns everything it printed.
fn run(name: &str) -> String {
    let dir = env::var_os("ZEX_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/test-data/zex")));
    let path = dir.join(name);
    let program = fs::read(&path)
        .unwrap_or_else(|err| panic!("{}: {err} (run scripts/fetch-test-data.sh)", path.display()));

    let mut memory = vec![0; 0x10000];
    memory[TPA..TPA + program.len()].copy_from_slice(&program);
    // JP to the "BDOS" at 0x0005: its address is also the stack top
    memory[BDOS as usize] = 0xc3;
    memory[6..8].copy_from_slice(&STACK_TOP.to_le_bytes());
    let mut bus = Memory(memory);

    let mut cpu = Cpu::new();
    cpu.regs.pc = TPA as u16;
    cpu.regs.sp = STACK_TOP;
    let mut output = String::new();
    loop {
        match cpu.regs.pc {
            0x0000 => return output,
            BDOS => {
                let start = output.len();
                match cpu.regs.c {
                    // C_WRITE: character in E
                    2 => output.push(cpu.regs.e as char),
                    // C_WRITESTR: string at DE, ended by '$'
                    9 => {
                        let mut address = cpu.regs.de() as usize;
                        while bus.0[address] != b'$' {
                            output.push(bus.0[address] as char);
                            address += 1;
                        }
                    }
                    function => panic!("unexpected BDOS function {function}"),
                }
                // Progress, visible with --nocapture
                print!("{}", &output[start..]);
                // RET
                let sp = cpu.regs.sp as usize;
                cpu.regs.pc = u16::from_le_bytes([bus.0[sp], bus.0[sp + 1]]);
                cpu.regs.sp = cpu.regs.sp.wrapping_add(2);
            }
            _ => {
                cpu.step(&mut bus);
            }
        }
    }
}

fn check(name: &str) {
    let output = run(name);
    assert!(
        output.contains("Tests complete"),
        "{name} did not finish:\n{output}"
    );
    assert!(
        !output.contains("ERROR"),
        "{name} reported errors:\n{output}"
    );
}

#[test]
#[ignore = "needs test-data/zex/zexdoc.com, runs for a few seconds in release"]
fn zexdoc() {
    check("zexdoc.com");
}

#[test]
#[ignore = "needs test-data/zex/zexall.com, runs for a few seconds in release"]
fn zexall() {
    check("zexall.com");
}
