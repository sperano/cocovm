//! Internal request/reply types passed between the MCP layer
//! (`control::tools`) and the manager (`manager::control`). No longer a wire
//! format — everything crosses in-process on an `mpsc` channel — so only
//! [`Stick`] and [`WatchAccess`] keep a `Deserialize` impl, for parsing a
//! tool call's arguments.

use std::path::PathBuf;

use coco_core::decb::DecbSegment;
use coco_core::{MachineVariant, MemorySize};
use serde::Deserialize;

use crate::UI_DRIVES;
use crate::machine_def::{CartridgeDTO, SlotDTO};

mod breakpoints;
mod debug;
pub use breakpoints::{
    AddrSpan, BreakOutcome, BreakpointInfo, DebugPoints, StopCause, TraceDump, WatchAccess,
    WatchRange, watch_kind_id,
};
pub use debug::{CC_FLAGS, CpuRegisters, DisasmLine, RegisterWrites, StepOutcome, state_id};

/// A literal or compiled regex used by `wait_for_text`.
#[derive(Clone, Debug)]
pub enum TextMatcher {
    Literal(String),
    Regex { source: String, regex: regex::Regex },
}

impl TextMatcher {
    pub fn new(pattern: String, regex: bool) -> Result<Self, String> {
        let length = pattern.chars().count();
        if length > super::MAX_WAIT_PATTERN_CHARS {
            return Err(format!(
                "pattern is {length} characters; at most {} per call",
                super::MAX_WAIT_PATTERN_CHARS
            ));
        }
        if regex {
            let compiled = regex::Regex::new(&pattern)
                .map_err(|error| format!("invalid regular expression: {error}"))?;
            Ok(Self::Regex {
                source: pattern,
                regex: compiled,
            })
        } else {
            Ok(Self::Literal(pattern))
        }
    }

    pub fn is_match(&self, screen: &ScreenSnapshot) -> bool {
        let text = screen.lines.join("\n");
        match self {
            Self::Literal(pattern) => text.contains(pattern),
            Self::Regex { regex, .. } => regex.is_match(&text),
        }
    }
}

impl PartialEq for TextMatcher {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Literal(left), Self::Literal(right)) => left == right,
            (Self::Regex { source: left, .. }, Self::Regex { source: right, .. }) => left == right,
            _ => false,
        }
    }
}

impl Eq for TextMatcher {}

/// One request from a tool call. `vm` names the target by manager slug;
/// `None` selects "the only running VM", an error when there are several.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub vm: Option<String>,
    pub action: Action,
}

/// How a `screenshot` scales the raw framebuffer before encoding it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenshotOptions {
    /// Stretch the frame to the display's 4:3 shape (`crate::TARGET_ASPECT`),
    /// as the emulator window shows it, so pixels come out square.
    pub aspect_correct: bool,
    /// Upper bound on the image's longer side, in pixels; the image shrinks
    /// to fit, keeping its shape. `None` leaves the size alone.
    pub max_size: Option<u32>,
}

impl Default for ScreenshotOptions {
    /// What a client that passes no options gets: aspect-corrected, unbounded.
    fn default() -> Self {
        Self {
            aspect_correct: true,
            max_size: None,
        }
    }
}

/// What a request asks the app to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Every machine the manager knows, with its lifecycle state.
    ListVms,
    /// Start (or resume) the named VM; a no-op if it is already running.
    StartVm,
    /// Power the named VM off the way the manager's Stop does: write dirty
    /// media back, then drop the VM. A no-op if it is already powered off.
    StopVm,
    /// Freeze the named VM to disk the way the manager's Suspend does: write
    /// dirty media back, save its state, then pause it. A no-op if it is
    /// already suspended.
    SuspendVm,
    /// The text screen decoded as lines, plus the video-mode summary.
    ScreenText,
    /// The current framebuffer as a PNG, scaled as the options say.
    Screenshot(ScreenshotOptions),
    /// Captured printer-port text, optionally cleared after this snapshot.
    ReadPrinter {
        clear: bool,
    },
    /// Type `text` through the symbolic type-ahead; replies once drained.
    TypeText {
        text: String,
    },
    /// Hold every named key together for `hold_fields` fields, then release.
    PressKeys {
        keys: Vec<String>,
        hold_fields: Option<u32>,
    },
    /// Set joystick axes/buttons; `None` leaves that input as it was.
    /// `release` hands the port back to the host's own input source.
    Joystick {
        stick: Stick,
        x: Option<u8>,
        y: Option<u8>,
        button1: Option<bool>,
        button2: Option<bool>,
        release: bool,
    },
    /// Mount the disk image at `path` in floppy `drive` (0-based).
    InsertDisk {
        drive: usize,
        path: String,
    },
    EjectDisk {
        drive: usize,
    },
    /// Mount the cassette image (`.cas` or `.wav`) at `path`.
    InsertTape {
        path: PathBuf,
    },
    EjectTape,
    /// Move the tape head back to the start.
    RewindTape,
    /// Replace the cartridge port's occupant, or one MultiPak slot's.
    InsertCartridge {
        target: CartridgeTarget,
    },
    /// Empty the cartridge port, or MultiPak `slot` (0-based) when given.
    RemoveCartridge {
        slot: Option<usize>,
    },
    /// Move the MultiPak's front-panel switch to `slot` (0-based).
    SetMPISwitch {
        slot: usize,
    },
    /// Mount the virtual hard disk image at `path` in VHD `drive` (0-based).
    InsertVHD {
        drive: usize,
        path: PathBuf,
    },
    EjectVHD {
        drive: usize,
    },
    /// Mount the disk image at `path` in DriveWire `drive` (0-based).
    InsertDriveWireDisk {
        drive: usize,
        path: PathBuf,
    },
    EjectDriveWireDisk {
        drive: usize,
    },
    /// Reset the machine; `hard` power-cycles (clears RAM).
    Reset {
        hard: bool,
    },
    /// Pause (`false`) or resume (`true`) emulation.
    SetRunning {
        running: bool,
    },
    /// Let `fields` video fields elapse before replying. With
    /// `fast_forward`, the VM runs them as fast as the host allows, with
    /// its audio dropped, instead of at the wall clock's pace.
    Wait {
        fields: u32,
        fast_forward: bool,
    },
    /// Wait until decoded screen text matches, or until `timeout_fields`
    /// pass. `fast_forward` as for [`Action::Wait`]; the run ends on the
    /// first field after which the screen matches.
    WaitForText {
        matcher: TextMatcher,
        timeout_fields: u32,
        fast_forward: bool,
    },
    /// Read `len` bytes from `addr` without side effects.
    Peek {
        addr: MemAddr,
        len: u16,
    },
    /// Write `bytes` starting at `addr`: through the bus, with its side
    /// effects, for a logical address; straight into RAM for a physical one.
    Poke {
        addr: MemAddr,
        bytes: Vec<u8>,
    },
    /// Write fully validated binary segments through the logical bus, in
    /// order, then optionally set the MC6809 program counter.
    LoadBinary {
        segments: Vec<DecbSegment>,
        exec_address: Option<u16>,
    },
    /// Save the complete machine state to a host path or quick-state slot.
    SaveState {
        target: StateTarget,
    },
    /// Replace the machine with the state from a host path or quick-state slot.
    LoadState {
        target: StateTarget,
    },
    /// The CPU registers, live or paused.
    GetRegisters,
    /// Write CPU registers; refused while the VM runs.
    SetRegisters {
        writes: RegisterWrites,
    },
    /// Execute `count` CPU units on a paused VM.
    Step {
        count: u32,
    },
    /// Disassemble `count` instructions from `addr`, or from the PC when
    /// `None`, through the logical memory map.
    Disassemble {
        addr: Option<u16>,
        count: u16,
    },
    /// Add a PC breakpoint, or change whether an existing one is enabled.
    SetBreakpoint {
        addr: u16,
        enabled: bool,
    },
    /// Remove the breakpoint at `addr`, or every breakpoint when `None`.
    ClearBreakpoint {
        addr: Option<u16>,
    },
    /// Every breakpoint and watchpoint.
    ListBreakpoints,
    /// Watch every address of `span` for `access`.
    SetWatchpoint {
        span: AddrSpan,
        access: WatchAccess,
    },
    /// Remove the watchpoints inside `span`, or every one when `None`.
    ClearWatchpoint {
        span: Option<AddrSpan>,
    },
    /// Resume the VM and reply once the debugger stops it: a breakpoint, a
    /// watchpoint, `max_fields` fields, or `max_instructions` CPU steps.
    /// `fast_forward` as for [`Action::Wait`].
    RunUntilBreak {
        max_fields: u32,
        max_instructions: Option<u64>,
        fast_forward: bool,
    },
    /// Turn instruction tracing on or off; `clear` empties the ring first.
    SetTrace {
        enabled: bool,
        clear: bool,
    },
    /// The newest `count` entries of the trace ring.
    GetTrace {
        count: u16,
    },
}

/// What an [`Action::InsertCartridge`] installs, in a machine definition's
/// `[peripherals].cartridge` format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CartridgeTarget {
    /// Straight into the cartridge port, replacing whatever is there.
    Port(CartridgeDTO),
    /// Into MultiPak `slot`, 0-based after MCP argument validation.
    Slot { slot: usize, occupant: SlotDTO },
}

/// Where a save-state action reads or writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateTarget {
    Path(PathBuf),
    /// A quick-state index, 0-based after MCP argument validation.
    Slot(usize),
}

/// Where an [`Action::Peek`]/[`Action::Poke`] address points.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemAddr {
    /// A CPU address, decoded through the current MMU (or SAM) map.
    Logical(u16),
    /// A byte offset into installed RAM, bypassing the memory map: the
    /// offsets the debugger's Physical RAM view shows.
    Physical(u32),
}

/// Which joystick port a [`Action::Joystick`] request drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stick {
    Left,
    Right,
}

impl Stick {
    /// The `coco_core::joystick` port index.
    pub fn index(self) -> usize {
        match self {
            Stick::Left => coco_core::joystick::LEFT,
            Stick::Right => coco_core::joystick::RIGHT,
        }
    }
}

/// One reply from the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Response {
    Ok(Reply),
    Err(ControlError),
}

/// A failed request, optionally carrying the last decoded screen snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlError {
    /// Human-readable error summary.
    pub message: String,
    /// Last decoded screen for condition-wait timeouts.
    pub screen: Option<ScreenSnapshot>,
}

impl ControlError {
    pub fn with_screen(message: impl Into<String>, screen: ScreenSnapshot) -> Self {
        Self {
            message: message.into(),
            screen: Some(screen),
        }
    }
}

impl From<String> for ControlError {
    fn from(message: String) -> Self {
        Self {
            message,
            screen: None,
        }
    }
}

impl From<&str> for ControlError {
    fn from(message: &str) -> Self {
        message.to_string().into()
    }
}

impl std::fmt::Display for ControlError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ControlError {}

/// The successful payload of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    /// The action completed with nothing to report.
    Done,
    Vms(Vec<VmInfo>),
    Screen(ScreenSnapshot),
    Screenshot {
        png_base64: String,
        width: u32,
        height: u32,
    },
    Printer(PrinterOutput),
    Bytes(Vec<u8>),
    Registers(CpuRegisters),
    Stepped(StepOutcome),
    Disassembly(Vec<DisasmLine>),
    DebugPoints(DebugPoints),
    Break(BreakOutcome),
    Trace(TraceDump),
}

/// Text captured from bytes delivered to a VM's printer port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrinterOutput {
    pub text: String,
    pub truncated: bool,
}

/// Decoded screen text, video mode, and a validated insertion position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenSnapshot {
    /// Fixed-width decoded character rows.
    pub lines: Vec<String>,
    /// Diagnostic summary of the active video mode.
    pub mode: String,
    /// Validated ROM insertion position, or `None` outside known conventions.
    pub cursor: Option<coco_core::TextCursor>,
}

/// One manager entry as [`Action::ListVms`] reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VmInfo {
    pub slug: String,
    pub name: String,
    pub status: VmStatus,
    /// The live machine's model, or the definition's when no VM is alive.
    pub model: MachineVariant,
    /// The live machine's RAM size, or the definition's when no VM is alive.
    pub ram: MemorySize,
    pub cpu: Cpu,
    /// The cartridge-port occupant: the live VM's when one exists, or the
    /// definition's, with embedded paths resolved the way launching
    /// resolves them.
    pub cartridge: CartridgeDTO,
    /// `None` for a suspended VM whose window is closed: its media live in
    /// the saved state, which only a resume reads back.
    pub media: Option<VmMedia>,
}

/// [`VmInfo::model`]'s wire spelling, the same as a definition's
/// `[hardware].variant`.
pub fn model_id(variant: MachineVariant) -> &'static str {
    match variant {
        MachineVariant::Coco1 => "coco1",
        MachineVariant::Coco2 => "coco2",
        MachineVariant::Coco3 => "coco3",
    }
}

/// The CPU a VM runs. The emulator implements only the MC6809
/// (`crates/mc6809`); an HD6309 joins this enum once a core exists for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cpu {
    MC6809,
}

impl Cpu {
    /// Every CPU the emulator implements, in declaration order.
    pub const ALL: [Cpu; 1] = [Cpu::MC6809];

    /// The chip name, as listings spell it.
    pub fn as_str(self) -> &'static str {
        match self {
            Cpu::MC6809 => "MC6809",
        }
    }
}

/// Media paths by drive index, as [`VmInfo::media`] reports them: a live
/// VM's current mounts, or a powered-off VM's definition (what launching
/// mounts).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VmMedia {
    /// FD-502 floppies, indexed like `insert_disk`'s `drive`.
    pub disks: [Option<PathBuf>; UI_DRIVES],
    pub vhds: [Option<PathBuf>; UI_DRIVES],
    /// DriveWire disks; all empty when DriveWire is off.
    pub drivewire: [Option<PathBuf>; coco_core::drivewire::DRIVE_COUNT],
    pub tape: Option<PathBuf>,
}

/// A manager entry's lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VmStatus {
    Running,
    Suspended,
    PoweredOff,
}

impl VmStatus {
    /// Every state, in declaration order.
    pub const ALL: [VmStatus; 3] = [VmStatus::Running, VmStatus::Suspended, VmStatus::PoweredOff];

    /// The wire spelling, for human-readable listings.
    pub fn as_str(self) -> &'static str {
        match self {
            VmStatus::Running => "running",
            VmStatus::Suspended => "suspended",
            VmStatus::PoweredOff => "powered_off",
        }
    }
}

#[cfg(test)]
#[path = "protocol_test.rs"]
mod tests;
