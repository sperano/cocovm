//! The breakpoint, watchpoint and trace tools: `set_breakpoint`,
//! `clear_breakpoint`, `list_breakpoints`, `set_watchpoint`,
//! `clear_watchpoint`, `run_until_break`, `set_trace` and `get_trace`, with
//! their text and `structuredContent` renderings.

use coco_core::debug::TraceEntry;
use serde::Deserialize;
use serde_json::{Value, json};

use super::debug::{VmOnly, format_line, format_registers, invalid, line_json, registers_json};
use super::{Backend, finish, parse_args, structured_result, text_result};
use crate::control::jsonrpc::RpcError;
use crate::control::protocol::{
    Action, AddrSpan, BreakOutcome, DebugPoints, Reply, Request, StopCause, TraceDump, WatchAccess,
    WatchRange, watch_kind_id,
};
use crate::control::{
    DEFAULT_RUN_FIELDS, DEFAULT_TRACE_COUNT, MAX_RUN_FIELDS, MAX_RUN_INSTRUCTIONS, MAX_TRACE_COUNT,
    MAX_WATCH_LEN,
};

/// `set_watchpoint`'s and `clear_watchpoint`'s `len` when the call gives
/// none: the one address.
const DEFAULT_WATCH_LEN: u16 = 1;
/// The highest CPU logical address, where a watch range must end by.
const LAST_ADDR: u32 = u16::MAX as u32;

fn points_text(points: &DebugPoints) -> String {
    let mut lines = vec![if points.breakpoints.is_empty() {
        "breakpoints: none".to_string()
    } else {
        "breakpoints:".to_string()
    }];
    lines.extend(points.breakpoints.iter().map(|bp| {
        format!(
            "  ${:04X} {}, hits {}",
            bp.addr,
            enabled_word(bp.enabled),
            bp.hits
        )
    }));
    lines.push(if points.watchpoints.is_empty() {
        "watchpoints: none".to_string()
    } else {
        "watchpoints:".to_string()
    });
    lines.extend(points.watchpoints.iter().map(watch_line));
    lines.join("\n")
}

fn enabled_word(enabled: bool) -> &'static str {
    if enabled { "enabled" } else { "disabled" }
}

fn watch_line(range: &WatchRange) -> String {
    let span = if range.len == 1 {
        format!("${:04X}", range.addr)
    } else {
        format!(
            "${:04X}-${:04X}",
            range.addr,
            u32::from(range.addr) + range.len - 1
        )
    };
    let access = match (range.read, range.write) {
        (true, true) => "read/write",
        (true, false) => "read",
        (false, true) => "write",
        (false, false) => "no access",
    };
    format!(
        "  {span} {access}, {}, hits {}",
        enabled_word(range.enabled),
        range.hits
    )
}

fn points_json(points: &DebugPoints) -> Value {
    let breakpoints: Vec<Value> = points
        .breakpoints
        .iter()
        .map(|bp| json!({"addr": bp.addr, "enabled": bp.enabled, "hits": bp.hits}))
        .collect();
    let watchpoints: Vec<Value> = points
        .watchpoints
        .iter()
        .map(|range| {
            json!({
                "addr": range.addr,
                "len": range.len,
                "read": range.read,
                "write": range.write,
                "enabled": range.enabled,
                "hits": range.hits,
            })
        })
        .collect();
    json!({"breakpoints": breakpoints, "watchpoints": watchpoints})
}

fn points_reply(reply: Reply) -> Option<Value> {
    match reply {
        Reply::DebugPoints(points) => Some(structured_result(
            points_text(&points),
            points_json(&points),
        )),
        _ => None,
    }
}

/// `addr` and `len` as a span, checked to hold 1..=[`MAX_WATCH_LEN`]
/// addresses ending by $FFFF.
fn span(addr: u16, len: Option<u16>) -> Result<AddrSpan, RpcError> {
    let len = len.unwrap_or(DEFAULT_WATCH_LEN);
    if !(1..=MAX_WATCH_LEN).contains(&len) {
        return Err(invalid(&format!("`len` must be 1..={MAX_WATCH_LEN}")));
    }
    if u32::from(addr) + u32::from(len) - 1 > LAST_ADDR {
        return Err(invalid("the range must end by $FFFF"));
    }
    Ok(AddrSpan { addr, len })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetBreakpointArgs {
    #[serde(default)]
    vm: Option<String>,
    addr: u16,
    enabled: Option<bool>,
}

pub(super) fn dispatch_set_breakpoint(
    backend: &mut dyn Backend,
    args: Value,
) -> Result<Value, RpcError> {
    let SetBreakpointArgs { vm, addr, enabled } = parse_args(args)?;
    let action = Action::SetBreakpoint {
        addr,
        enabled: enabled.unwrap_or(true),
    };
    Ok(finish(backend, Request { vm, action }, points_reply))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClearBreakpointArgs {
    #[serde(default)]
    vm: Option<String>,
    addr: Option<u16>,
    #[serde(default)]
    all: bool,
}

pub(super) fn dispatch_clear_breakpoint(
    backend: &mut dyn Backend,
    args: Value,
) -> Result<Value, RpcError> {
    let ClearBreakpointArgs { vm, addr, all } = parse_args(args)?;
    if addr.is_some() == all {
        return Err(invalid("give `addr`, or `all: true`"));
    }
    let action = Action::ClearBreakpoint { addr };
    Ok(finish(backend, Request { vm, action }, points_reply))
}

pub(super) fn dispatch_list_breakpoints(
    backend: &mut dyn Backend,
    args: Value,
) -> Result<Value, RpcError> {
    let VmOnly { vm } = parse_args(args)?;
    let action = Action::ListBreakpoints;
    Ok(finish(backend, Request { vm, action }, points_reply))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetWatchpointArgs {
    #[serde(default)]
    vm: Option<String>,
    addr: u16,
    len: Option<u16>,
    access: Option<WatchAccess>,
}

pub(super) fn dispatch_set_watchpoint(
    backend: &mut dyn Backend,
    args: Value,
) -> Result<Value, RpcError> {
    let SetWatchpointArgs {
        vm,
        addr,
        len,
        access,
    } = parse_args(args)?;
    let action = Action::SetWatchpoint {
        span: span(addr, len)?,
        access: access.unwrap_or(WatchAccess::Write),
    };
    Ok(finish(backend, Request { vm, action }, points_reply))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClearWatchpointArgs {
    #[serde(default)]
    vm: Option<String>,
    addr: Option<u16>,
    len: Option<u16>,
    #[serde(default)]
    all: bool,
}

pub(super) fn dispatch_clear_watchpoint(
    backend: &mut dyn Backend,
    args: Value,
) -> Result<Value, RpcError> {
    let ClearWatchpointArgs { vm, addr, len, all } = parse_args(args)?;
    let span = match (addr, all) {
        (Some(addr), false) => Some(span(addr, len)?),
        (None, true) if len.is_none() => None,
        _ => {
            return Err(invalid(
                "give `addr` (and optionally `len`), or `all: true`",
            ));
        }
    };
    let action = Action::ClearWatchpoint { span };
    Ok(finish(backend, Request { vm, action }, points_reply))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RunUntilBreakArgs {
    #[serde(default)]
    vm: Option<String>,
    max_fields: Option<u32>,
    max_instructions: Option<u64>,
    #[serde(default)]
    fast_forward: bool,
}

pub(super) fn dispatch_run_until_break(
    backend: &mut dyn Backend,
    args: Value,
) -> Result<Value, RpcError> {
    let RunUntilBreakArgs {
        vm,
        max_fields,
        max_instructions,
        fast_forward,
    } = parse_args(args)?;
    let max_fields = max_fields.unwrap_or(DEFAULT_RUN_FIELDS);
    if !(1..=MAX_RUN_FIELDS).contains(&max_fields) {
        return Err(invalid(&format!(
            "`max_fields` must be 1..={MAX_RUN_FIELDS}"
        )));
    }
    if max_instructions.is_some_and(|max| !(1..=MAX_RUN_INSTRUCTIONS).contains(&max)) {
        return Err(invalid(&format!(
            "`max_instructions` must be 1..={MAX_RUN_INSTRUCTIONS}"
        )));
    }
    let action = Action::RunUntilBreak {
        max_fields,
        max_instructions,
        fast_forward,
    };
    Ok(finish(
        backend,
        Request { vm, action },
        |reply| match reply {
            Reply::Break(outcome) => Some(break_result(&outcome)),
            _ => None,
        },
    ))
}

fn stop_summary(reason: StopCause) -> String {
    match reason {
        StopCause::Breakpoint(addr) => format!("Stopped at the breakpoint at ${addr:04X}."),
        StopCause::Watchpoint { addr, kind } => format!(
            "Stopped by a {} of the watched address ${addr:04X}.",
            watch_kind_id(kind)
        ),
        StopCause::InstructionLimit => "Stopped: `max_instructions` ran out.".to_string(),
        StopCause::FieldLimit => "Stopped: `max_fields` ran out.".to_string(),
        StopCause::Paused => "Stopped: the VM was paused or suspended elsewhere.".to_string(),
    }
}

fn break_result(outcome: &BreakOutcome) -> Value {
    let text = format!(
        "{}\n{}\nnext: {}",
        stop_summary(outcome.reason),
        format_registers(&outcome.registers),
        format_line(&outcome.next)
    );
    let mut structured = json!({
        "reason": outcome.reason.id(),
        "registers": registers_json(&outcome.registers),
        "next": line_json(&outcome.next),
    });
    match outcome.reason {
        StopCause::Breakpoint(addr) => structured["addr"] = json!(addr),
        StopCause::Watchpoint { addr, kind } => {
            structured["addr"] = json!(addr);
            structured["access"] = json!(watch_kind_id(kind));
        }
        StopCause::InstructionLimit | StopCause::FieldLimit | StopCause::Paused => {}
    }
    structured_result(text, structured)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetTraceArgs {
    #[serde(default)]
    vm: Option<String>,
    enabled: bool,
    #[serde(default)]
    clear: bool,
}

pub(super) fn dispatch_set_trace(
    backend: &mut dyn Backend,
    args: Value,
) -> Result<Value, RpcError> {
    let SetTraceArgs { vm, enabled, clear } = parse_args(args)?;
    let action = Action::SetTrace { enabled, clear };
    Ok(finish(backend, Request { vm, action }, move |reply| {
        matches!(reply, Reply::Done).then(|| {
            let state = if enabled { "on" } else { "off" };
            let cleared = if clear { "; trace cleared" } else { "" };
            text_result(format!("Tracing {state}{cleared}."))
        })
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GetTraceArgs {
    #[serde(default)]
    vm: Option<String>,
    count: Option<u16>,
}

pub(super) fn dispatch_get_trace(
    backend: &mut dyn Backend,
    args: Value,
) -> Result<Value, RpcError> {
    let GetTraceArgs { vm, count } = parse_args(args)?;
    let count = count.unwrap_or(DEFAULT_TRACE_COUNT);
    if !(1..=MAX_TRACE_COUNT).contains(&count) {
        return Err(invalid(&format!("`count` must be 1..={MAX_TRACE_COUNT}")));
    }
    let action = Action::GetTrace { count };
    Ok(finish(
        backend,
        Request { vm, action },
        |reply| match reply {
            Reply::Trace(dump) => Some(trace_result(&dump)),
            _ => None,
        },
    ))
}

fn trace_result(dump: &TraceDump) -> Value {
    let text = if !dump.entries.is_empty() {
        dump.entries
            .iter()
            .map(TraceEntry::format)
            .collect::<Vec<_>>()
            .join("\n")
    } else if dump.enabled {
        "The trace is empty: no instruction has run since tracing was turned on or cleared."
            .to_string()
    } else {
        "The trace is empty: tracing is off; turn it on with set_trace.".to_string()
    };
    let entries: Vec<Value> = dump.entries.iter().map(trace_entry_json).collect();
    structured_result(text, json!({"enabled": dump.enabled, "entries": entries}))
}

fn trace_entry_json(entry: &TraceEntry) -> Value {
    json!({
        "pc": entry.pc,
        "a": entry.a,
        "b": entry.b,
        "x": entry.x,
        "y": entry.y,
        "u": entry.u,
        "s": entry.s,
        "dp": entry.dp,
        "cc": entry.cc,
    })
}

#[cfg(test)]
#[path = "breakpoints_test.rs"]
mod tests;
