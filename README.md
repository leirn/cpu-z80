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

Per-instruction tests come from
[SingleStepTests/z80](https://github.com/SingleStepTests/z80):

```sh
SST_DIR=path/to/z80/v1 cargo test -- --ignored --nocapture
```

## Status

Steps 1 to 5 of 6 done: the whole instruction set and interrupts. Unprefixed, CB, ED, DD
and FD (IX/IY, with the undocumented IXH/IXL/IYH/IYL), DDCB and FDCB
(including the undocumented copy of the result into a register), with exact
T-states, every flag (undocumented X/Y included, and those of repeated block
instructions) and the internal WZ (MEMPTR) and Q registers.

All of SingleStepTests passes: 1,604,000 tests over 1,604 files, comparing
registers, the internal WZ, Q and P, memory and T-states. Undefined ED
opcodes behave as 8 T-state NOPs.

Interrupts: NMI, IM 0 (RST from the bus, or any single-byte instruction),
IM 1, IM 2, the EI delay, HALT, RETN/RETI, and the NMOS bug that clears P/V
when an interrupt follows LD A,I or LD A,R. `tests/interrupts.rs` covers
them.

Next steps:

1. ~~Unprefixed opcodes~~
2. ~~CB prefix (rotations, shifts, BIT/SET/RES)~~
3. ~~ED prefix (16-bit arithmetic, block instructions, I/O, IM, RETI/RETN)~~
4. ~~DD/FD prefixes (IX/IY), then DDCB/FDCB~~
5. ~~IM 0, interrupt tests~~
6. zexdoc/zexall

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
