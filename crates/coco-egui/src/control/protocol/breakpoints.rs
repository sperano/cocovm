//! Request and reply payloads of the breakpoint, watchpoint and trace tools
//! (`set_breakpoint`, `clear_breakpoint`, `list_breakpoints`,
//! `set_watchpoint`, `clear_watchpoint`, `run_until_break`, `set_trace`,
//! `get_trace`).

use coco_core::debug::{TraceEntry, WatchKind};
use serde::Deserialize;

use super::{CpuRegisters, DisasmLine};

/// A PC breakpoint as the debugger holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BreakpointInfo {
    pub addr: u16,
    /// A disabled breakpoint is remembered but never stops the CPU.
    pub enabled: bool,
    /// Times a run stopped on it.
    pub hits: u64,
}

/// Consecutive watched addresses sharing the same directions and enabled
/// flag, listed as one range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WatchRange {
    /// The first watched address.
    pub addr: u16,
    /// Addresses in the range, at least 1. Wider than `u16`: a range can
    /// cover all 65,536 addresses.
    pub len: u32,
    pub read: bool,
    pub write: bool,
    pub enabled: bool,
    /// Stops on any address of the range.
    pub hits: u64,
}

/// Every breakpoint and watchpoint of one VM's debugger, by address.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DebugPoints {
    pub breakpoints: Vec<BreakpointInfo>,
    pub watchpoints: Vec<WatchRange>,
}

/// A run of CPU logical addresses: `len` addresses from `addr`, not
/// wrapping past $FFFF.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddrSpan {
    pub addr: u16,
    /// At least 1; `addr + len - 1` is at most $FFFF.
    pub len: u16,
}

impl AddrSpan {
    /// Every address of the span, in order.
    pub fn addrs(self) -> impl Iterator<Item = u16> {
        (0..self.len).map(move |offset| self.addr + offset)
    }
}

/// Which accesses a `set_watchpoint` traps, parsed from its `access`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatchAccess {
    Read,
    Write,
    ReadWrite,
}

impl WatchAccess {
    /// Every access, in declaration order.
    pub const ALL: [WatchAccess; 3] = [
        WatchAccess::Read,
        WatchAccess::Write,
        WatchAccess::ReadWrite,
    ];

    /// The wire spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            WatchAccess::Read => "read",
            WatchAccess::Write => "write",
            WatchAccess::ReadWrite => "read_write",
        }
    }

    /// `(read, write)`, as the debugger core takes them.
    pub fn directions(self) -> (bool, bool) {
        match self {
            WatchAccess::Read => (true, false),
            WatchAccess::Write => (false, true),
            WatchAccess::ReadWrite => (true, true),
        }
    }
}

/// Why a `run_until_break` stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopCause {
    /// The PC reached an enabled breakpoint; its instruction has not run.
    Breakpoint(u16),
    /// An instruction accessed a watched address; the PC is past it.
    Watchpoint { addr: u16, kind: WatchKind },
    /// The call's instruction budget ran out.
    InstructionLimit,
    /// The call's field budget ran out.
    FieldLimit,
    /// Something else paused the VM: `set_running`, the debugger window's
    /// Pause, or the manager's Suspend.
    Paused,
}

impl StopCause {
    /// Every cause's wire spelling, for the output schema.
    pub const IDS: [&'static str; 5] = [
        "breakpoint",
        "watchpoint",
        "instruction_limit",
        "field_limit",
        "paused",
    ];

    /// The wire spelling.
    pub fn id(self) -> &'static str {
        match self {
            StopCause::Breakpoint(_) => "breakpoint",
            StopCause::Watchpoint { .. } => "watchpoint",
            StopCause::InstructionLimit => "instruction_limit",
            StopCause::FieldLimit => "field_limit",
            StopCause::Paused => "paused",
        }
    }
}

/// The wire spelling of a watchpoint access direction.
pub fn watch_kind_id(kind: WatchKind) -> &'static str {
    match kind {
        WatchKind::Read => "read",
        WatchKind::Write => "write",
    }
}

/// What a `run_until_break` call ended with. The VM is paused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakOutcome {
    pub reason: StopCause,
    pub registers: CpuRegisters,
    /// The instruction at the PC.
    pub next: DisasmLine,
}

/// The newest entries of a VM's instruction trace ring.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceDump {
    /// Whether instructions are being recorded.
    pub enabled: bool,
    /// Registers before each retired instruction, oldest first.
    pub entries: Vec<TraceEntry>,
}
