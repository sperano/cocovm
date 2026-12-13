//! Request and reply payloads of the debugger tools (`get_registers`,
//! `set_registers`, `step`, `disassemble`).

use mc6809::{MC6809, State, cc};

use super::Cpu;

/// The condition-code bits by flag letter, `E` ($80) down to `C` ($01): the
/// order the debugger's Registers panel and the 6809 literature print them.
pub const CC_FLAGS: [(char, u8); 8] = [
    ('E', cc::ENTIRE),
    ('F', cc::FIRQ_MASK),
    ('H', cc::HALF_CARRY),
    ('I', cc::IRQ_MASK),
    ('N', cc::NEGATIVE),
    ('Z', cc::ZERO),
    ('V', cc::OVERFLOW),
    ('C', cc::CARRY),
];

/// A snapshot of the CPU's programmer-visible registers. `D` is not stored:
/// it is `A:B` ([`Self::d`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuRegisters {
    pub cpu: Cpu,
    pub a: u8,
    pub b: u8,
    pub x: u16,
    pub y: u16,
    pub u: u16,
    pub s: u16,
    pub pc: u16,
    pub dp: u8,
    pub cc: u8,
    /// Executing, or halted by `SYNC`/`CWAI` until an interrupt.
    pub state: State,
    /// CPU cycles since the last reset.
    pub cycles: u64,
}

impl CpuRegisters {
    pub fn capture(cpu: &MC6809) -> Self {
        Self {
            cpu: Cpu::MC6809,
            a: cpu.a,
            b: cpu.b,
            x: cpu.x,
            y: cpu.y,
            u: cpu.u,
            s: cpu.s,
            pc: cpu.pc,
            dp: cpu.dp,
            cc: cpu.cc,
            state: cpu.state,
            cycles: cpu.cycles,
        }
    }

    /// Accumulator `D`, the `A:B` pair.
    pub fn d(&self) -> u16 {
        u16::from_be_bytes([self.a, self.b])
    }
}

/// The wire spelling of a CPU [`State`].
pub fn state_id(state: State) -> &'static str {
    match state {
        State::Running => "running",
        State::Syncing => "syncing",
        State::Waiting => "waiting",
    }
}

/// The registers a `set_registers` call writes; `None` leaves one as it was.
/// `cc` is written first, then `cc_set` bits are set and `cc_clear` bits
/// cleared, so single flags can change without restating the others.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RegisterWrites {
    pub a: Option<u8>,
    pub b: Option<u8>,
    pub x: Option<u16>,
    pub y: Option<u16>,
    pub u: Option<u16>,
    pub s: Option<u16>,
    pub pc: Option<u16>,
    pub dp: Option<u8>,
    pub cc: Option<u8>,
    pub cc_set: u8,
    pub cc_clear: u8,
}

/// One disassembled instruction read through the CPU's logical memory map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisasmLine {
    pub addr: u16,
    /// The instruction's bytes, opcode (and page prefix) first.
    pub bytes: Vec<u8>,
    /// `"???"` for an illegal opcode.
    pub mnemonic: String,
    /// Empty for an inherent-mode instruction.
    pub operand: String,
}

/// What a `step` call did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepOutcome {
    /// CPU units executed: instructions, or idle cycles while `SYNC`/`CWAI`
    /// waits. Below the requested count only when a cartridge held the CPU
    /// halted for the whole step budget.
    pub executed: u32,
    pub registers: CpuRegisters,
    /// The instruction at the new PC.
    pub next: DisasmLine,
}
