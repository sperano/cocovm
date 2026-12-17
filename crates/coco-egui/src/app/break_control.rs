//! Per-VM handlers for the breakpoint, watchpoint and trace tools. They edit
//! the debugger window's own `coco_core::debug::Debugger`, so a breakpoint
//! set over MCP shows in the window and one set in the window stops an MCP
//! `run_until_break`. Editing breakpoints, watchpoints and tracing works
//! while the VM runs, as the window's lists do.

use coco_core::debug::Debugger;

use super::debug_control::disassemble_one;
use super::fast_forward::FAST_FORWARD_BUSY_ERROR;
use crate::CocoApp;
use crate::control::{
    AddrSpan, BreakOutcome, BreakpointInfo, DebugPoints, StopCause, TraceDump, WatchAccess,
    WatchRange,
};

impl CocoApp {
    /// `set_breakpoint`: add a breakpoint at `addr`, or re-enable one,
    /// keeping its hit count; `enabled: false` leaves it disabled.
    pub(crate) fn set_breakpoint(&mut self, addr: u16, enabled: bool) -> DebugPoints {
        let core = self.debugger.core_mut();
        core.add_breakpoint(addr);
        core.set_breakpoint_enabled(addr, enabled);
        self.debug_points()
    }

    /// `clear_breakpoint`: remove the breakpoint at `addr`, or every one
    /// when `None`. Naming an address with no breakpoint is an error.
    pub(crate) fn clear_breakpoint(&mut self, addr: Option<u16>) -> Result<DebugPoints, String> {
        let core = self.debugger.core_mut();
        match addr {
            Some(addr) if core.breakpoint(addr).is_none() => {
                return Err(format!("no breakpoint at ${addr:04X}"));
            }
            Some(addr) => core.remove_breakpoint(addr),
            None => core.clear_breakpoints(),
        }
        Ok(self.debug_points())
    }

    /// `list_breakpoints`.
    pub(crate) fn debug_points(&self) -> DebugPoints {
        let core = self.debugger.core();
        DebugPoints {
            breakpoints: breakpoint_infos(core),
            watchpoints: watch_ranges(core),
        }
    }

    /// `set_watchpoint`: watch every address of `span` for `access`,
    /// replacing the directions of addresses already watched.
    pub(crate) fn set_watchpoint(&mut self, span: AddrSpan, access: WatchAccess) -> DebugPoints {
        let (read, write) = access.directions();
        let core = self.debugger.core_mut();
        for addr in span.addrs() {
            core.add_watchpoint(addr, read, write);
        }
        self.debug_points()
    }

    /// `clear_watchpoint`: remove the watchpoints inside `span`, or every
    /// one when `None`. A span holding none is an error.
    pub(crate) fn clear_watchpoint(
        &mut self,
        span: Option<AddrSpan>,
    ) -> Result<DebugPoints, String> {
        let core = self.debugger.core_mut();
        let Some(span) = span else {
            core.clear_watchpoints();
            return Ok(self.debug_points());
        };
        let watched: Vec<u16> = span
            .addrs()
            .filter(|&addr| core.watchpoint(addr).is_some())
            .collect();
        if watched.is_empty() {
            let last = span.addr + (span.len - 1);
            return Err(format!("no watchpoint in ${:04X}-${last:04X}", span.addr));
        }
        for addr in watched {
            core.remove_watchpoint(addr);
        }
        Ok(self.debug_points())
    }

    /// `run_until_break`: resume the VM under the debugger's limits, and
    /// with `fast_forward` run it unthrottled for up to `max_fields`.
    /// Refused while another `run_until_break`, or with `fast_forward`
    /// another fast-forward, is in progress.
    pub(crate) fn start_break_run(
        &mut self,
        max_fields: u32,
        max_instructions: Option<u64>,
        fast_forward: bool,
    ) -> Result<(), String> {
        if fast_forward && self.is_fast_forwarding() {
            return Err(FAST_FORWARD_BUSY_ERROR.to_string());
        }
        self.debugger
            .start_break_run(max_fields, max_instructions)?;
        self.set_running(true);
        if fast_forward {
            let target = self.fields_run + u64::from(max_fields);
            self.start_fast_forward(target, None)?;
        }
        Ok(())
    }

    /// The reply to a `run_until_break` that stopped for `reason`.
    pub(crate) fn break_outcome(&self, reason: StopCause) -> BreakOutcome {
        BreakOutcome {
            reason,
            registers: self.cpu_registers(),
            next: disassemble_one(&self.machine, self.machine.cpu.pc),
        }
    }

    /// `set_trace`: record (or stop recording) every retired instruction;
    /// `clear` empties the ring first.
    pub(crate) fn set_trace(&mut self, enabled: bool, clear: bool) {
        let core = self.debugger.core_mut();
        if clear {
            core.clear_trace();
        }
        core.trace_enabled = enabled;
    }

    /// `get_trace`: the newest `count` trace entries, oldest first.
    pub(crate) fn trace_dump(&self, count: u16) -> TraceDump {
        let core = self.debugger.core();
        let trace = core.trace();
        let skip = trace.len().saturating_sub(usize::from(count));
        let entries = trace.skip(skip).copied().collect();
        TraceDump {
            enabled: core.trace_enabled,
            entries,
        }
    }
}

fn breakpoint_infos(core: &Debugger) -> Vec<BreakpointInfo> {
    let mut infos: Vec<BreakpointInfo> = core
        .breakpoints()
        .map(|(addr, bp)| BreakpointInfo {
            addr,
            enabled: bp.enabled,
            hits: bp.hits,
        })
        .collect();
    infos.sort_unstable_by_key(|info| info.addr);
    infos
}

/// The watchpoints by address, consecutive ones with the same directions
/// and enabled flag merged into one range.
fn watch_ranges(core: &Debugger) -> Vec<WatchRange> {
    let mut watched: Vec<_> = core.watchpoints().collect();
    watched.sort_unstable_by_key(|&(addr, _)| addr);
    let mut ranges: Vec<WatchRange> = Vec::new();
    for (addr, wp) in watched {
        if let Some(last) = ranges.last_mut()
            && u32::from(last.addr) + last.len == u32::from(addr)
            && (last.read, last.write, last.enabled) == (wp.read, wp.write, wp.enabled)
        {
            last.len += 1;
            last.hits += wp.hits;
            continue;
        }
        ranges.push(WatchRange {
            addr,
            len: 1,
            read: wp.read,
            write: wp.write,
            enabled: wp.enabled,
            hits: wp.hits,
        });
    }
    ranges
}

#[cfg(test)]
#[path = "break_control_test.rs"]
mod tests;
