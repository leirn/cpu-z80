# cpu-z80

Bus-agnostic Zilog Z80 CPU core in Rust (`no_std`), built on
[cpu-bus](https://github.com/leirn/cpu-bus), meant for the TI-83
family, the Mega Drive sound CPU, the Master System, the ZX Spectrum and
similar machines.

## Usage

The machine implements `cpu_bus::Bus8` (memory and time), `cpu_bus::IoBus`
(`IN`/`OUT` get the full 16-bit address) and `cpu_z80::Bus` (interrupt
acknowledge, with a default). Before each machine cycle the CPU calls `tick`
with its length in T-states (4 for an opcode fetch, 3 for a memory access, 4
for I/O), so peripherals can be advanced there.

```rust
use cpu_z80::cpu_bus::{Bus8, IoBus};
use cpu_z80::{Bus, Cpu};

struct Machine { ram: [u8; 0x10000] }

impl Bus8 for Machine {
    fn read(&mut self, addr: u16) -> u8 { self.ram[addr as usize] }
    fn write(&mut self, addr: u16, value: u8) { self.ram[addr as usize] = value; }
}

impl IoBus for Machine {
    fn io_read(&mut self, _port: u16) -> u8 { 0xFF }
    fn io_write(&mut self, _port: u16, _value: u8) {}
}

impl Bus for Machine {}

let mut machine = Machine { ram: [0; 0x10000] };
let mut cpu = Cpu::new();
let t_states = cpu.step(&mut machine);
```

## Tests

`cargo test` runs the unit tests and the interrupt tests
(`tests/interrupts.rs`).

The conformance suites are not stored in this repository (they are large,
and zexdoc/zexall are GPL-2.0). `scripts/fetch-test-data.sh` downloads them
into `test-data/`, pinned to fixed commits:

- [zexdoc and zexall](https://github.com/agn453/ZEXALL), Frank Cringle's
  instruction set exercisers. They run as CP/M programs (the runner provides
  the BDOS calls they use) and check a CRC of every instruction group
  against a real Z80, documented flags only for zexdoc, all flags for
  zexall. About a minute each:

  ```sh
  cargo test --release --test zex -- --ignored --nocapture
  ```

- [SingleStepTests/z80](https://github.com/SingleStepTests/z80), which
  compare registers, the internal WZ, Q and P, memory and T-states after
  each instruction. A subset of 33 files by default, all 1,604 with
  `SST_ALL=1`:

  ```sh
  SST_DIR=test-data/sst cargo test --release --test single_step -- --ignored --nocapture
  ```

CI runs all of the above, with the SingleStepTests subset.

## Status

Complete: the whole instruction set, undocumented opcodes and flags
included, with exact T-states, and interrupts.

- zexdoc and zexall pass.
- All of SingleStepTests passes: 1,604,000 tests over 1,604 files.
  Undefined ED opcodes behave as 8 T-state NOPs.
- Interrupts: NMI, IM 0 (RST from the bus, or any single-byte instruction),
  IM 1, IM 2, the EI delay, HALT, RETN/RETI, and the NMOS bug that clears
  P/V when an interrupt follows LD A,I or LD A,R.

The code is split as follows:

| File | Content |
|---|---|
| `src/cpu/mod.rs` | `Cpu`, `step`, interrupts, DD/FD prefixes (`Index`: HL, IX or IY), bus cycles (M1, memory, I/O) |
| `src/cpu/registers.rs` | registers, register pairs, flags |
| `src/cpu/decode.rs` | opcode decoding from the `x/y/z/p/q` bit fields |
| `src/cpu/alu.rs` | arithmetic, logic, rotations, DAA, SCF/CCF |
| `src/cpu/prefix_cb.rs` | CB prefix: rotations and shifts, BIT, RES, SET; DDCB/FDCB |
| `src/cpu/prefix_ed.rs` | ED prefix: ADC/SBC HL, I/O through (C), block instructions, IM, RETI/RETN, I/R, RRD/RLD |

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
