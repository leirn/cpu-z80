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

Skeleton: reset, NMI, IM 1 and IM 2, HALT, EI shadow, R register, and the
`NOP`, `EX AF,AF'`, `LD A,n`, `HALT`, `DI`, `EI` opcodes. Still to do: the
rest of the unprefixed opcodes, the CB/DD/ED/FD prefixes, IM 0, and the
WZ/Q internal registers.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.

Unless you explicitly state otherwise, any contribution intentionally
submitted for inclusion in the work by you, as defined in the Apache-2.0
license, shall be dual licensed as above, without any additional terms or
conditions.
