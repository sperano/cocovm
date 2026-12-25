//! The app's built-in MCP server: `cocovm` itself answers MCP over HTTP
//! ("streamable HTTP" transport, JSON responses only) on `127.0.0.1:<port>`,
//! or on every interface when both a bearer token and `control_bind_all` are
//! set (`control::auth`), rather than a separate proxy process. An accept thread ([`ControlServer`])
//! hands each connection to its own thread, which parses HTTP and JSON-RPC
//! and answers `initialize`/`ping`/`tools/list`/notifications itself
//! (`control::http`, `control::jsonrpc`, `control::mcp`); a `tools/call` or
//! `resources/read` (`control::resources`) becomes a [`Request`] queued for
//! the frame loop (`manager::control::drain_control`). The connection thread
//! blocks on the [`ReplyHandle`] channel for that request's [`Response`],
//! then [`control::tools`] formats it into MCP content.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

pub mod auth;
pub mod enter_basic;
pub mod http;
pub mod jsonrpc;
pub mod key_names;
pub mod mcp;
pub mod protocol;
pub mod resources;
mod server;
mod session;
pub mod tool_defs;
pub mod tools;

pub use auth::{BearerToken, ControlAccess};
pub use protocol::{
    Action, AddrSpan, BreakOutcome, BreakpointInfo, CartridgeTarget, ControlError, Cpu,
    CpuRegisters, DebugPoints, DisasmLine, MemAddr, PrinterOutput, RegisterWrites, Reply, Request,
    Response, ScreenSnapshot, ScreenshotOptions, StateTarget, StepOutcome, Stick, StopCause,
    TextMatcher, TraceDump, VmInfo, VmMedia, VmStatus, WatchAccess, WatchRange,
};
pub use server::ControlServer;

/// Loopback port the app listens on unless told otherwise.
pub const DEFAULT_PORT: u16 = 6809;
/// Environment variable naming the control port, read by `cli.rs`.
pub const PORT_ENV: &str = "COCOVM_CONTROL_PORT";
/// Environment variable carrying the MCP bearer token (`--control-token`).
pub const TOKEN_ENV: &str = "COCOVM_CONTROL_TOKEN";
/// Environment variable for `--control-bind-all`.
pub const BIND_ALL_ENV: &str = "COCOVM_CONTROL_BIND_ALL";
/// Path the MCP endpoint answers on; anything else is a 404.
pub(crate) const MCP_PATH: &str = "/mcp";
/// Upper bound on a single `wait` request, in fields (one minute at 60 Hz).
pub const MAX_WAIT_FIELDS: u32 = 3600;
/// Most characters accepted in a `wait_for_text` literal or regex pattern.
pub const MAX_WAIT_PATTERN_CHARS: usize = 1024;
/// Upper bound on a single `press_keys` hold, in fields.
pub const MAX_HOLD_FIELDS: u32 = 600;
/// Default hold for `press_keys` when the request gives none: long enough
/// for the ROM's keyboard scan to register the tap (see `TYPE_HOLD_FIELDS`
/// in `main.rs`, which this mirrors).
pub const DEFAULT_HOLD_FIELDS: u32 = 2;
/// Largest `peek` a single request may ask for.
pub const MAX_PEEK_LEN: u16 = 4096;
/// Most bytes a single `poke` may write.
pub const MAX_POKE_LEN: usize = 4096;
/// Highest physical RAM offset the `peek`/`poke` schemas admit: the last
/// byte of the largest RAM option. The app rejects any offset past the
/// target machine's own installed RAM.
pub const MAX_PHYSICAL_ADDR: u32 = (coco_core::config::MemorySize::K2048.bytes() - 1) as u32;
/// Most CPU units a single `step` may execute.
pub const MAX_STEP_COUNT: u32 = 10_000;
/// Instructions a `disassemble` lists when the call gives no count.
pub const DEFAULT_DISASSEMBLE_COUNT: u16 = 16;
/// Most instructions a single `disassemble` may list.
pub const MAX_DISASSEMBLE_COUNT: u16 = 256;
/// Most addresses one `set_watchpoint` or `clear_watchpoint` range covers.
pub const MAX_WATCH_LEN: u16 = 4096;
/// Fields a `run_until_break` runs when the call gives no limit: ten
/// seconds of emulated time at 60 Hz.
pub const DEFAULT_RUN_FIELDS: u32 = 600;
/// Most fields one `run_until_break` runs: [`MAX_WAIT_FIELDS`], so its
/// deferred reply fits [`CONTROL_REPLY_TIMEOUT`] as a `wait` does.
pub const MAX_RUN_FIELDS: u32 = MAX_WAIT_FIELDS;
/// Most CPU steps one `run_until_break` may be limited to: more than
/// [`MAX_RUN_FIELDS`] fields execute even at the CoCo 3's double speed.
pub const MAX_RUN_INSTRUCTIONS: u64 = 100_000_000;
/// Trace entries a `get_trace` returns when the call gives no count.
pub const DEFAULT_TRACE_COUNT: u16 = 64;
/// Most entries one `get_trace` returns: the whole trace ring.
pub const MAX_TRACE_COUNT: u16 = coco_core::debug::DEFAULT_TRACE_CAP as u16;
/// Smallest `max_size` a `screenshot` accepts: an image needs a pixel.
pub const MIN_SCREENSHOT_SIZE: u32 = 1;
/// Most characters a single `type_text` may queue — about a minute of typing
/// at the nominal tap pace, so the deferred reply stays bounded.
pub const MAX_TYPE_TEXT_CHARS: usize = 600;
/// Most characters a single `enter_basic` listing may hold. `enter_basic`
/// types one line per deferred request, so this bounds the whole call (about
/// 14 minutes at the nominal tap pace), not any one reply.
pub const MAX_ENTER_BASIC_CHARS: usize = 8192;
/// Most accepted client sockets served at once. Additional clients receive
/// HTTP 503 without getting a connection thread.
pub(crate) const MAX_CONTROL_CONNECTIONS: usize = 32;
/// Most `tools/call` requests waiting for the UI thread.
pub(crate) const MAX_INCOMING_CONTROL_REQUESTS: usize = 16;
/// Most HTTP sessions retained across all connections.
pub(crate) const MAX_CONTROL_SESSIONS: usize = 64;
/// Idle HTTP session lifetime. A later request with an expired ID receives
/// the same 404 as any other unknown session.
pub(crate) const CONTROL_SESSION_IDLE_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// Bounds reads from slow clients and writes to clients that stop reading.
pub(crate) const CONTROL_IO_TIMEOUT: Duration = Duration::from_secs(30);
/// Longest a connection thread waits for the UI to answer an accepted call.
/// This exceeds the nominal length of any deferred operation and its margin;
/// a `type_text` into a target that stalls between keys can still hit it.
pub(crate) const CONTROL_REPLY_TIMEOUT: Duration = Duration::from_secs(90);
/// Called from the accept/connection threads whenever a request lands, so a
/// frame loop that only repaints on events wakes up to service it.
pub type Wake = Arc<dyn Fn() + Send + Sync>;

/// A request waiting for the frame loop, with the channel its reply goes
/// back on. Holding it past the frame it arrived in is the deferral
/// mechanism: reply whenever the work is done.
pub struct Incoming {
    pub request: Request,
    reply: ReplyHandle,
}

impl Incoming {
    /// Build one directly from its parts — for tests that need an
    /// [`Incoming`] without a real HTTP connection behind it (see
    /// [`ReplyHandle::new`]).
    #[cfg(test)]
    pub(crate) fn new(request: Request, reply: ReplyHandle) -> Self {
        Self { request, reply }
    }

    /// Send the reply; a connection that has since closed is not an error.
    /// Production code goes through [`Self::into_parts`] instead, since a
    /// deferred request needs its [`ReplyHandle`] kept past the frame the
    /// request arrived in — this is the direct, immediate-reply shape tests
    /// use.
    #[cfg(test)]
    pub(crate) fn reply(self, response: Response) {
        self.reply.reply(response);
    }

    /// Split into the request (to consume) and the handle that answers it.
    pub fn into_parts(self) -> (Request, ReplyHandle) {
        (self.request, self.reply)
    }
}

/// The channel a request's reply goes back on, once it is done.
pub struct ReplyHandle {
    tx: mpsc::Sender<Response>,
    abandoned: Arc<AtomicBool>,
}

impl ReplyHandle {
    /// Build a handle directly from its reply channel — for tests that need
    /// a [`ReplyHandle`]/[`Incoming`] without a real HTTP connection.
    #[cfg(test)]
    pub(crate) fn new(tx: mpsc::Sender<Response>) -> Self {
        Self {
            tx,
            abandoned: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Send the reply; a connection that has since closed is not an error.
    pub fn reply(self, response: Response) {
        let _ = self.tx.send(response);
    }

    /// Whether the connection stopped waiting for this reply.
    pub(crate) fn is_abandoned(&self) -> bool {
        self.abandoned.load(Ordering::Acquire)
    }

    #[cfg(test)]
    pub(crate) fn abandon_for_test(&self) {
        self.abandoned.store(true, Ordering::Release);
    }
}
