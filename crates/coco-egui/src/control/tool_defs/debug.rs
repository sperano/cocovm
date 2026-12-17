//! Definitions of the debugger tools: `get_registers`, `set_registers`,
//! `step` and `disassemble`.

use serde_json::{Value, json};

use super::{
    DESTRUCTIVE, DESTRUCTIVE_IDEMPOTENT, READ_ONLY, byte_schema, object_schema, tool_with_output,
    vm_property,
};
use mc6809::State;

use crate::control::protocol::{CC_FLAGS, state_id};
use crate::control::{DEFAULT_DISASSEMBLE_COUNT, MAX_DISASSEMBLE_COUNT, MAX_STEP_COUNT};

/// Every CPU state, for the `state` enum.
const CPU_STATES: [State; 3] = [State::Running, State::Syncing, State::Waiting];

/// Why `set_registers` and `step` fail on a running VM, shared by both
/// descriptions.
const PAUSE_FIRST: &str = "Refused while the VM is running: pause it with set_running \
    (running: false) first. The VM is not paused for you, so it never stays paused \
    without being asked to.";

pub(super) fn word_schema() -> Value {
    json!({"type": "integer", "minimum": 0, "maximum": u16::MAX})
}

/// `{"e": .., "c": ..}` with one boolean property per CC flag.
fn flags_properties() -> Value {
    CC_FLAGS
        .iter()
        .map(|&(letter, _)| {
            (
                letter.to_ascii_lowercase().to_string(),
                json!({"type": "boolean"}),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into()
}

fn flag_names() -> Vec<String> {
    CC_FLAGS
        .iter()
        .map(|&(letter, _)| letter.to_ascii_lowercase().to_string())
        .collect()
}

pub(super) fn registers_schema() -> Value {
    let flag_names = flag_names();
    let names: Vec<&str> = flag_names.iter().map(String::as_str).collect();
    let mut flags = object_schema(flags_properties(), &names);
    flags["description"] = json!("CC broken out by flag, E (bit 7) to C (bit 0).");
    object_schema(
        json!({
            "cpu": {"type": "string", "description": "The CPU, such as \"MC6809\"."},
            "pc": word_schema(),
            "a": byte_schema(),
            "b": byte_schema(),
            "d": {
                "type": "integer", "minimum": 0, "maximum": u16::MAX,
                "description": "A:B, A in the high byte."
            },
            "x": word_schema(),
            "y": word_schema(),
            "u": word_schema(),
            "s": word_schema(),
            "dp": byte_schema(),
            "cc": byte_schema(),
            "flags": flags,
            "state": {
                "type": "string",
                "enum": CPU_STATES.map(state_id),
                "description": "\"syncing\" and \"waiting\": halted by SYNC or CWAI until \
                    an interrupt."
            },
            "cycles": {"type": "integer", "minimum": 0, "description": "CPU cycles since reset."}
        }),
        &[
            "cpu", "pc", "a", "b", "d", "x", "y", "u", "s", "dp", "cc", "flags", "state", "cycles",
        ],
    )
}

/// An input schema that rejects properties it does not name, as the
/// handlers' argument parsing does.
pub(super) fn closed_input_schema(properties: Value) -> Value {
    let mut schema = object_schema(properties, &[]);
    schema["additionalProperties"] = json!(false);
    schema
}

pub(super) fn line_schema() -> Value {
    object_schema(
        json!({
            "addr": word_schema(),
            "bytes": {"type": "array", "items": byte_schema(), "minItems": 1},
            "mnemonic": {
                "type": "string",
                "description": "\"???\" for an illegal opcode."
            },
            "operand": {"type": "string", "description": "Empty for inherent instructions."}
        }),
        &["addr", "bytes", "mnemonic", "operand"],
    )
}

pub(super) fn get_registers(include_annotations: bool) -> Value {
    tool_with_output(
        "get_registers",
        "Read the MC6809 registers: PC, A, B, D, X, Y, U, S, DP and CC (also broken out \
         as the E F H I N Z V C flags), whether the CPU is halted by SYNC or CWAI, and the \
         cycle count. Works while the VM runs, as a snapshot between video fields.",
        closed_input_schema(json!({"vm": vm_property()})),
        registers_schema(),
        READ_ONLY,
        include_annotations,
    )
}

pub(super) fn set_registers(include_annotations: bool) -> Value {
    let mut flags = object_schema(flags_properties(), &[]);
    flags["additionalProperties"] = json!(false);
    flags["description"] = json!(
        "Set (true) or clear (false) single CC flags, applied after `cc`; \
         flags left out keep their value."
    );
    let input = closed_input_schema(json!({
            "vm": vm_property(),
            "pc": word_schema(),
            "a": byte_schema(),
            "b": byte_schema(),
            "d": {
                "type": "integer", "minimum": 0, "maximum": u16::MAX,
                "description": "Sets A:B. Not allowed together with `a` or `b`."
            },
            "x": word_schema(),
            "y": word_schema(),
            "u": word_schema(),
            "s": word_schema(),
            "dp": byte_schema(),
            "cc": byte_schema(),
            "flags": flags
    }));
    tool_with_output(
        "set_registers",
        format!(
            "Write MC6809 registers. Registers left out keep their value; name at least one. \
             Returns every register after the write. {PAUSE_FIRST}"
        ),
        input,
        registers_schema(),
        DESTRUCTIVE_IDEMPOTENT,
        include_annotations,
    )
}

pub(super) fn step(include_annotations: bool) -> Value {
    tool_with_output(
        "step",
        format!(
            "Execute `count` instructions, ignoring breakpoints, then return the registers \
             and the next instruction. While the CPU is halted by SYNC or CWAI, each step \
             is one idle cycle that waits for an interrupt. {PAUSE_FIRST}"
        ),
        closed_input_schema(json!({
            "vm": vm_property(),
            "count": {
                "type": "integer",
                "minimum": 1,
                "maximum": MAX_STEP_COUNT,
                "default": 1
            }
        })),
        object_schema(
            json!({
                "executed": {
                    "type": "integer",
                    "minimum": 0,
                    "maximum": MAX_STEP_COUNT,
                    "description": "Instructions executed; fewer than `count` only when a \
                        cartridge held the CPU halted."
                },
                "registers": registers_schema(),
                "next": line_schema()
            }),
            &["executed", "registers", "next"],
        ),
        DESTRUCTIVE,
        include_annotations,
    )
}

pub(super) fn disassemble(include_annotations: bool) -> Value {
    tool_with_output(
        "disassemble",
        "Disassemble MC6809 instructions from memory as the CPU sees it now, through the \
         current memory map, without side effects. Bytes that aren't code disassemble \
         anyway; illegal opcodes show as \"???\". Works while the VM runs.",
        closed_input_schema(json!({
            "vm": vm_property(),
            "addr": {
                "type": "integer",
                "minimum": 0,
                "maximum": u16::MAX,
                "description": "Start address; defaults to the PC."
            },
            "count": {
                "type": "integer",
                "minimum": 1,
                "maximum": MAX_DISASSEMBLE_COUNT,
                "default": DEFAULT_DISASSEMBLE_COUNT,
                "description": "Instructions to list; the listing wraps past $FFFF."
            }
        })),
        object_schema(
            json!({
                "lines": {
                    "type": "array",
                    "items": line_schema(),
                    "maxItems": MAX_DISASSEMBLE_COUNT
                }
            }),
            &["lines"],
        ),
        READ_ONLY,
        include_annotations,
    )
}

#[cfg(test)]
#[path = "debug_test.rs"]
mod tests;
