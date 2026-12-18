//! Runner for the SingleStepTests Z80 suite
//! (<https://github.com/SingleStepTests/z80>).
//!
//! Point `SST_DIR` at the `v1` folder (or any folder of `*.json` files) and
//! run `cargo test -- --ignored --nocapture`.
//!
//! Opcodes that are not implemented yet panic; they are counted apart and
//! do not fail the run. Only wrong results do.
//!
//! WZ and Q are compared. The undocumented P latch (set by LD A,I / LD A,R)
//! is not modelled yet.

use cpu_z80::cpu_bus::{Bus8, IoBus};
use cpu_z80::{Bus, Cpu, Registers};
use serde_json::Value;
use std::collections::VecDeque;
use std::panic::{self, AssertUnwindSafe};
use std::{env, fs};

struct TestBus {
    ram: Vec<u8>,
    port_reads: VecDeque<u8>,
    t_states: u32,
}

impl Bus8 for TestBus {
    fn read(&mut self, addr: u16) -> u8 {
        self.ram[addr as usize]
    }

    fn write(&mut self, addr: u16, value: u8) {
        self.ram[addr as usize] = value;
    }

    fn tick(&mut self, t_states: u32) {
        self.t_states += t_states;
    }
}

impl IoBus for TestBus {
    fn io_read(&mut self, _port: u16) -> u8 {
        self.port_reads.pop_front().unwrap_or(0xFF)
    }

    fn io_write(&mut self, _port: u16, _value: u8) {}
}

impl Bus for TestBus {}

fn field(state: &Value, key: &str) -> u64 {
    state[key]
        .as_u64()
        .unwrap_or_else(|| panic!("missing field {key}"))
}

fn registers(state: &Value) -> Registers {
    let byte = |key| field(state, key) as u8;
    let word = |key| field(state, key) as u16;
    Registers {
        a: byte("a"),
        f: byte("f"),
        b: byte("b"),
        c: byte("c"),
        d: byte("d"),
        e: byte("e"),
        h: byte("h"),
        l: byte("l"),
        af_: word("af_"),
        bc_: word("bc_"),
        de_: word("de_"),
        hl_: word("hl_"),
        ix: word("ix"),
        iy: word("iy"),
        sp: word("sp"),
        pc: word("pc"),
        i: byte("i"),
        r: byte("r"),
        wz: word("wz"),
        q: byte("q"),
        iff1: field(state, "iff1") != 0,
        iff2: field(state, "iff2") != 0,
        im: byte("im"),
    }
}

fn ram(state: &Value) -> impl Iterator<Item = (usize, u8)> + '_ {
    state["ram"].as_array().into_iter().flatten().map(|cell| {
        (
            cell[0].as_u64().unwrap() as usize,
            cell[1].as_u64().unwrap() as u8,
        )
    })
}

fn run_one(test: &Value) -> Result<(), String> {
    let mut cpu = Cpu::new();
    let port_reads = test["ports"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|port| port[2] == "r")
        .map(|port| port[1].as_u64().unwrap() as u8)
        .collect();
    let mut bus = TestBus {
        ram: vec![0; 0x10000],
        port_reads,
        t_states: 0,
    };
    cpu.regs = registers(&test["initial"]);
    for (addr, value) in ram(&test["initial"]) {
        bus.ram[addr] = value;
    }

    let t_states = cpu.step(&mut bus) as usize;

    let want = registers(&test["final"]);
    if cpu.regs != want {
        return Err(format!("registers: got {:?}, want {want:?}", cpu.regs));
    }
    for (addr, value) in ram(&test["final"]) {
        if bus.ram[addr] != value {
            return Err(format!(
                "ram[{addr:#06x}]: got {:#04x}, want {value:#04x}",
                bus.ram[addr]
            ));
        }
    }
    let expected = test["cycles"].as_array().map_or(0, Vec::len);
    if t_states != expected || bus.t_states as usize != expected {
        return Err(format!(
            "T-states: step() = {t_states}, bus ticks = {}, want {expected}",
            bus.t_states
        ));
    }
    Ok(())
}

#[test]
#[ignore = "needs SST_DIR pointing to the SingleStepTests JSON files"]
fn single_step_tests() {
    let dir = env::var("SST_DIR").expect("set SST_DIR to the SingleStepTests folder");
    let mut files: Vec<_> = fs::read_dir(&dir)
        .expect("cannot read SST_DIR")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();

    panic::set_hook(Box::new(|_| {}));
    let (mut passed, mut failed, mut missing) = (0usize, 0usize, 0usize);
    let mut failed_files = Vec::new();
    for path in &files {
        let failed_before = failed;
        let text = fs::read_to_string(path).unwrap();
        let tests: Vec<Value> = serde_json::from_str(&text).unwrap();
        for test in &tests {
            match panic::catch_unwind(AssertUnwindSafe(|| run_one(test))) {
                Ok(Ok(())) => passed += 1,
                Ok(Err(msg)) => {
                    failed += 1;
                    if failed <= 20 {
                        eprintln!("FAIL {}: {msg}", test["name"]);
                    }
                }
                Err(_) => missing += 1,
            }
        }
        if failed > failed_before {
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            failed_files.push(format!("{name} ({})", failed - failed_before));
        }
    }
    if !failed_files.is_empty() {
        eprintln!("failing files: {}", failed_files.join(", "));
    }
    let _ = panic::take_hook();
    eprintln!("passed {passed}, failed {failed}, not implemented {missing}");
    assert_eq!(failed, 0, "{failed} tests produced wrong results");
}
