/// Bus as seen by the Z80: the common [`cpu_bus::Bus8`] memory bus, the
/// [`cpu_bus::IoBus`] port space, plus the interrupt acknowledge cycle.
///
/// Time is counted in T-states. Before each access the CPU calls `tick`
/// with the length of the machine cycle (4 for an opcode fetch, 3 for a
/// memory read or write, 4 for an I/O access) and for every internal cycle.
/// A machine that needs cycle accuracy advances its other components there.
pub trait Bus: cpu_bus::IoBus {
    /// Byte put on the data bus by the interrupting device during an
    /// interrupt acknowledge (used in IM 2, and IM 0 later).
    /// Default: 0xFF, as on a floating bus.
    fn interrupt_ack(&mut self) -> u8 {
        0xFF
    }
}
