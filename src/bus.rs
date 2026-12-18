/// Memory, I/O and clock as seen by the Z80.
///
/// Time is counted in T-states. Before each access the CPU calls
/// [`Bus::tick`] with the length of the machine cycle (4 for an opcode
/// fetch, 3 for a memory read or write, 4 for an I/O access) and for every
/// internal cycle. A machine that needs cycle accuracy advances its other
/// components inside `tick`.
pub trait Bus {
    /// Reads one byte of memory.
    fn read(&mut self, addr: u16) -> u8;

    /// Writes one byte of memory.
    fn write(&mut self, addr: u16, value: u8);

    /// Reads an I/O port (`IN`). The full 16-bit address bus is passed.
    fn io_read(&mut self, port: u16) -> u8;

    /// Writes an I/O port (`OUT`). The full 16-bit address bus is passed.
    fn io_write(&mut self, port: u16, value: u8);

    /// Advances time by `t_states`. Default: does nothing.
    fn tick(&mut self, _t_states: u32) {}

    /// Byte put on the data bus by the interrupting device during an
    /// interrupt acknowledge (used in IM 2, and IM 0 later).
    /// Default: 0xFF, as on a floating bus.
    fn interrupt_ack(&mut self) -> u8 {
        0xFF
    }
}
