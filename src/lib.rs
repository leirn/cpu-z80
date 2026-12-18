//! Zilog Z80 CPU core.
//!
//! The core knows nothing about memory maps or peripherals: the host machine
//! implements [`Bus`] (memory, I/O ports and time) and drives the CPU with
//! [`Cpu::step`].
#![no_std]
#![forbid(unsafe_code)]

mod bus;
mod cpu;

pub use bus::Bus;
pub use cpu::{Cpu, Registers, flags};
pub use cpu_bus;
