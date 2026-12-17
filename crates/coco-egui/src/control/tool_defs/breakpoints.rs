//! Definitions of the breakpoint, watchpoint and trace tools:
//! `set_breakpoint`, `clear_breakpoint`, `list_breakpoints`,
//! `set_watchpoint`, `clear_watchpoint`, `run_until_break`, `set_trace` and
//! `get_trace`.

use serde_json::{Value, json};

use super::debug::{closed_input_schema, line_schema, registers_schema, word_schema};
use super::{
    DESTRUCTIVE, DESTRUCTIVE_IDEMPOTENT, READ_ONLY, byte_schema, fast_forward_property,
    object_schema, tool_with_output, vm_property,
};
use crate::control::protocol::{StopCause, WatchAccess};
use crate::control::{
    DEFAULT_RUN_FIELDS, DEFAULT_TRACE_COUNT, MAX_RUN_FIELDS, MAX_RUN_INSTRUCTIONS, MAX_TRACE_COUNT,
    MAX_WATCH_LEN,
};

/// Shared by every tool here: they edit the debugger window's own lists.
const SHARED: &str = "The debugger window shows and edits the same breakpoints and \
    watchpoints.";

/// [`closed_input_schema`] requiring `required`.
fn closed_schema(properties: Value, required: &[&str]) -> Value {
    let mut schema = closed_input_schema(properties);
    schema["required"] = json!(required);
    schema
}

fn count_schema() -> Value {
    json!({"type": "integer", "minimum": 0})
}

fn points_schema() -> Value {
    let breakpoint = object_schema(
        json!({
            "addr": word_schema(),
            "enabled": {"type": "boolean"},
            "hits": count_schema()
        }),
        &["addr", "enabled", "hits"],
    );
    let watch_range = object_schema(
        json!({
            "addr": word_schema(),
            "len": {
                "type": "integer", "minimum": 1, "maximum": u32::from(u16::MAX) + 1,
                "description": "Consecutive addresses with the same settings, listed as one range."
            },
            "read": {"type": "boolean"},
            "write": {"type": "boolean"},
            "enabled": {"type": "boolean"},
            "hits": {
                "type": "integer", "minimum": 0,
                "description": "Stops on any address of the range."
            }
        }),
        &["addr", "len", "read", "write", "enabled", "hits"],
    );
    object_schema(
        json!({
            "breakpoints": {"type": "array", "items": breakpoint},
            "watchpoints": {"type": "array", "items": watch_range}
        }),
        &["breakpoints", "watchpoints"],
    )
}

fn len_property(description: &str) -> Value {
    json!({
        "type": "integer",
        "minimum": 1,
        "maximum": MAX_WATCH_LEN,
        "default": 1,
        "description": description
    })
}

fn all_property(what: &str) -> Value {
    json!({
        "type": "boolean",
        "description": format!("Remove every {what}; give this instead of `addr`.")
    })
}

pub(super) fn set_breakpoint(include_annotations: bool) -> Value {
    tool_with_output(
        "set_breakpoint",
        format!(
            "Stop the CPU when the PC reaches `addr`, before that instruction runs, \
             during run_until_break or a normal run (which pauses the VM). Setting an \
             existing breakpoint keeps its hit count. Returns every breakpoint and \
             watchpoint. {SHARED}"
        ),
        closed_schema(
            json!({
                "vm": vm_property(),
                "addr": word_schema(),
                "enabled": {
                    "type": "boolean",
                    "default": true,
                    "description": "false keeps the breakpoint without stopping on it."
                }
            }),
            &["addr"],
        ),
        points_schema(),
        DESTRUCTIVE_IDEMPOTENT,
        include_annotations,
    )
}

pub(super) fn clear_breakpoint(include_annotations: bool) -> Value {
    tool_with_output(
        "clear_breakpoint",
        format!(
            "Remove the breakpoint at `addr`, or every breakpoint with `all`. Fails when \
             `addr` has no breakpoint. Returns every breakpoint and watchpoint left. {SHARED}"
        ),
        closed_input_schema(json!({
            "vm": vm_property(),
            "addr": word_schema(),
            "all": all_property("breakpoint")
        })),
        points_schema(),
        DESTRUCTIVE_IDEMPOTENT,
        include_annotations,
    )
}

pub(super) fn list_breakpoints(include_annotations: bool) -> Value {
    tool_with_output(
        "list_breakpoints",
        format!("List every breakpoint and watchpoint with its hit count. {SHARED}"),
        closed_input_schema(json!({"vm": vm_property()})),
        points_schema(),
        READ_ONLY,
        include_annotations,
    )
}

pub(super) fn set_watchpoint(include_annotations: bool) -> Value {
    tool_with_output(
        "set_watchpoint",
        format!(
            "Stop the CPU after an instruction reads or writes a CPU address in \
             `addr`..`addr + len - 1`, during run_until_break or a normal run (which \
             pauses the VM). Reads include opcode and operand fetches. Addresses already \
             watched take the new `access` and are enabled again if disabled. Returns every breakpoint and watchpoint. {SHARED}"
        ),
        closed_schema(
            json!({
                "vm": vm_property(),
                "addr": word_schema(),
                "len": len_property("Addresses to watch from `addr`; the range must end by $FFFF."),
                "access": {
                    "type": "string",
                    "enum": WatchAccess::ALL.map(WatchAccess::as_str),
                    "default": "write"
                }
            }),
            &["addr"],
        ),
        points_schema(),
        DESTRUCTIVE_IDEMPOTENT,
        include_annotations,
    )
}

pub(super) fn clear_watchpoint(include_annotations: bool) -> Value {
    tool_with_output(
        "clear_watchpoint",
        format!(
            "Remove the watchpoints on `addr`..`addr + len - 1`, or every watchpoint with \
             `all`. Fails when the range holds none. Returns every breakpoint and \
             watchpoint left. {SHARED}"
        ),
        closed_input_schema(json!({
            "vm": vm_property(),
            "addr": word_schema(),
            "len": len_property("Addresses to clear from `addr`; the range must end by $FFFF."),
            "all": all_property("watchpoint")
        })),
        points_schema(),
        DESTRUCTIVE_IDEMPOTENT,
        include_annotations,
    )
}

fn break_schema() -> Value {
    object_schema(
        json!({
            "reason": {"type": "string", "enum": StopCause::IDS},
            "addr": {
                "type": "integer", "minimum": 0, "maximum": u16::MAX,
                "description": "The breakpoint, or the watched address accessed."
            },
            "access": {
                "type": "string",
                "enum": ["read", "write"],
                "description": "For a watchpoint: the access that tripped it."
            },
            "registers": registers_schema(),
            "next": line_schema()
        }),
        &["reason", "registers", "next"],
    )
}

pub(super) fn run_until_break(include_annotations: bool) -> Value {
    tool_with_output(
        "run_until_break",
        "Resume the VM (paused or not) and reply when it stops: at a breakpoint, after an \
         instruction that trips a watchpoint, after `max_fields` video fields (60 are \
         about 1 second of emulated time), after `max_instructions`, or when something \
         else pauses it. Returns why, the registers and the next instruction. The VM is \
         left paused, so get_registers, step and this tool can continue from there. A run \
         that starts on a breakpoint runs that instruction instead of stopping at once.",
        closed_input_schema(json!({
            "vm": vm_property(),
            "max_fields": {
                "type": "integer",
                "minimum": 1,
                "maximum": MAX_RUN_FIELDS,
                "default": DEFAULT_RUN_FIELDS
            },
            "max_instructions": {
                "type": "integer",
                "minimum": 1,
                "maximum": MAX_RUN_INSTRUCTIONS,
                "description": "Stop after this many instructions (a cycle a cartridge \
                    holds the CPU halted counts as one). No limit by default."
            },
            "fast_forward": fast_forward_property()
        })),
        break_schema(),
        DESTRUCTIVE,
        include_annotations,
    )
}

pub(super) fn set_trace(include_annotations: bool) -> Value {
    super::tool(
        "set_trace",
        "Turn the instruction trace on or off. While on, the registers before every \
         instruction the VM runs go into a ring of the newest entries, read with \
         get_trace. Off by default.",
        closed_schema(
            json!({
                "vm": vm_property(),
                "enabled": {"type": "boolean"},
                "clear": {
                    "type": "boolean",
                    "default": false,
                    "description": "Empty the trace first."
                }
            }),
            &["enabled"],
        ),
        DESTRUCTIVE_IDEMPOTENT,
        include_annotations,
    )
}

pub(super) fn get_trace(include_annotations: bool) -> Value {
    let entry = object_schema(
        json!({
            "pc": word_schema(),
            "a": byte_schema(),
            "b": byte_schema(),
            "x": word_schema(),
            "y": word_schema(),
            "u": word_schema(),
            "s": word_schema(),
            "dp": byte_schema(),
            "cc": byte_schema()
        }),
        &["pc", "a", "b", "x", "y", "u", "s", "dp", "cc"],
    );
    tool_with_output(
        "get_trace",
        format!(
            "The last `count` instructions the VM ran while set_trace was on, oldest \
             first: the registers before each one, as `PC:  A=.. B=.. X=.. Y=.. U=.. \
             S=.. DP=.. CC=..` lines. The trace holds the newest {MAX_TRACE_COUNT}."
        ),
        closed_input_schema(json!({
            "vm": vm_property(),
            "count": {
                "type": "integer",
                "minimum": 1,
                "maximum": MAX_TRACE_COUNT,
                "default": DEFAULT_TRACE_COUNT
            }
        })),
        object_schema(
            json!({
                "enabled": {"type": "boolean", "description": "Whether tracing is on."},
                "entries": {"type": "array", "items": entry, "maxItems": MAX_TRACE_COUNT}
            }),
            &["enabled", "entries"],
        ),
        READ_ONLY,
        include_annotations,
    )
}

#[cfg(test)]
#[path = "breakpoints_test.rs"]
mod tests;
