//! The debugger tools: `get_registers`, `set_registers`, `step` and
//! `disassemble`, with their text and `structuredContent` renderings.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Backend, finish, parse_args, structured_result};
use crate::control::jsonrpc::{INVALID_PARAMS, RpcError};
use crate::control::protocol::{
    Action, CC_FLAGS, CpuRegisters, DisasmLine, RegisterWrites, Reply, Request, StepOutcome,
    state_id,
};
use crate::control::{DEFAULT_DISASSEMBLE_COUNT, MAX_DISASSEMBLE_COUNT, MAX_STEP_COUNT};

/// Most bytes one MC6809 instruction takes: page prefix, opcode, indexed
/// postbyte and a 16-bit offset.
const MAX_INSN_BYTES: usize = 5;
/// Width of a listing's byte column: [`MAX_INSN_BYTES`] two-digit bytes
/// separated by spaces.
const BYTE_COLUMN_CHARS: usize = MAX_INSN_BYTES * 3 - 1;
/// Width of a listing's mnemonic column (the longest is five letters).
const MNEMONIC_COLUMN_CHARS: usize = 6;
/// `step`'s count when the call gives none.
const DEFAULT_STEP_COUNT: u32 = 1;

/// `CC` as flag letters, `E` to `C`, with `.` for a clear bit.
fn flag_letters(cc: u8) -> String {
    CC_FLAGS
        .iter()
        .map(|&(letter, bit)| if cc & bit != 0 { letter } else { '.' })
        .collect()
}

pub(super) fn format_registers(regs: &CpuRegisters) -> String {
    format!(
        "{}: PC={:04X} A={:02X} B={:02X} D={:04X} X={:04X} Y={:04X} U={:04X} S={:04X} \
         DP={:02X} CC={:02X} ({})\nstate: {}, cycles: {}",
        regs.cpu.as_str(),
        regs.pc,
        regs.a,
        regs.b,
        regs.d(),
        regs.x,
        regs.y,
        regs.u,
        regs.s,
        regs.dp,
        regs.cc,
        flag_letters(regs.cc),
        state_id(regs.state),
        regs.cycles
    )
}

pub(super) fn registers_json(regs: &CpuRegisters) -> Value {
    let flags: Map<String, Value> = CC_FLAGS
        .iter()
        .map(|&(letter, bit)| {
            (
                letter.to_ascii_lowercase().to_string(),
                json!(regs.cc & bit != 0),
            )
        })
        .collect();
    json!({
        "cpu": regs.cpu.as_str(),
        "pc": regs.pc,
        "a": regs.a,
        "b": regs.b,
        "d": regs.d(),
        "x": regs.x,
        "y": regs.y,
        "u": regs.u,
        "s": regs.s,
        "dp": regs.dp,
        "cc": regs.cc,
        "flags": flags,
        "state": state_id(regs.state),
        "cycles": regs.cycles,
    })
}

/// One listing line: address, bytes, mnemonic, operand.
pub(super) fn format_line(line: &DisasmLine) -> String {
    let bytes = line
        .bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ");
    let text = format!(
        "{:04X}  {bytes:<BYTE_COLUMN_CHARS$}  {:<MNEMONIC_COLUMN_CHARS$}{}",
        line.addr, line.mnemonic, line.operand
    );
    text.trim_end().to_string()
}

pub(super) fn line_json(line: &DisasmLine) -> Value {
    json!({
        "addr": line.addr,
        "bytes": line.bytes,
        "mnemonic": line.mnemonic,
        "operand": line.operand,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct VmOnly {
    #[serde(default)]
    pub(super) vm: Option<String>,
}

pub(super) fn dispatch_get_registers(
    backend: &mut dyn Backend,
    args: Value,
) -> Result<Value, RpcError> {
    let VmOnly { vm } = parse_args(args)?;
    let req = Request {
        vm,
        action: Action::GetRegisters,
    };
    Ok(finish(backend, req, registers_reply))
}

fn registers_reply(reply: Reply) -> Option<Value> {
    match reply {
        Reply::Registers(regs) => Some(structured_result(
            format_registers(&regs),
            registers_json(&regs),
        )),
        _ => None,
    }
}

/// `set_registers`' `flags`: each named flag is set (`true`) or cleared.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct FlagArgs {
    e: Option<bool>,
    f: Option<bool>,
    h: Option<bool>,
    i: Option<bool>,
    n: Option<bool>,
    z: Option<bool>,
    v: Option<bool>,
    c: Option<bool>,
}

impl FlagArgs {
    /// `(bits to set, bits to clear)`.
    fn masks(&self) -> (u8, u8) {
        let values = [
            self.e, self.f, self.h, self.i, self.n, self.z, self.v, self.c,
        ];
        let mut set = 0;
        let mut clear = 0;
        for (&(_, bit), value) in CC_FLAGS.iter().zip(values) {
            match value {
                Some(true) => set |= bit,
                Some(false) => clear |= bit,
                None => {}
            }
        }
        (set, clear)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetRegistersArgs {
    #[serde(default)]
    vm: Option<String>,
    a: Option<u8>,
    b: Option<u8>,
    d: Option<u16>,
    x: Option<u16>,
    y: Option<u16>,
    u: Option<u16>,
    s: Option<u16>,
    pc: Option<u16>,
    dp: Option<u8>,
    cc: Option<u8>,
    flags: Option<FlagArgs>,
}

pub(super) fn invalid(message: &str) -> RpcError {
    RpcError::new(INVALID_PARAMS, format!("invalid arguments: {message}"))
}

/// The writes a `set_registers` call names. `d` sets `A:B`, so naming it
/// with `a` or `b` is ambiguous; a call naming nothing is a mistake.
fn register_writes(args: SetRegistersArgs) -> Result<RegisterWrites, RpcError> {
    if args.d.is_some() && (args.a.is_some() || args.b.is_some()) {
        return Err(invalid("give `d` or `a`/`b`, not both"));
    }
    let (a, b) = match args.d {
        Some(d) => {
            let [hi, lo] = d.to_be_bytes();
            (Some(hi), Some(lo))
        }
        None => (args.a, args.b),
    };
    let (cc_set, cc_clear) = args.flags.unwrap_or_default().masks();
    let writes = RegisterWrites {
        a,
        b,
        x: args.x,
        y: args.y,
        u: args.u,
        s: args.s,
        pc: args.pc,
        dp: args.dp,
        cc: args.cc,
        cc_set,
        cc_clear,
    };
    if writes == RegisterWrites::default() {
        return Err(invalid("name at least one register or flag"));
    }
    Ok(writes)
}

pub(super) fn dispatch_set_registers(
    backend: &mut dyn Backend,
    args: Value,
) -> Result<Value, RpcError> {
    let args: SetRegistersArgs = parse_args(args)?;
    let vm = args.vm.clone();
    let writes = register_writes(args)?;
    let req = Request {
        vm,
        action: Action::SetRegisters { writes },
    };
    Ok(finish(backend, req, registers_reply))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StepArgs {
    #[serde(default)]
    vm: Option<String>,
    count: Option<u32>,
}

pub(super) fn dispatch_step(backend: &mut dyn Backend, args: Value) -> Result<Value, RpcError> {
    let StepArgs { vm, count } = parse_args(args)?;
    let count = count.unwrap_or(DEFAULT_STEP_COUNT);
    if !(1..=MAX_STEP_COUNT).contains(&count) {
        return Err(invalid(&format!("`count` must be 1..={MAX_STEP_COUNT}")));
    }
    let req = Request {
        vm,
        action: Action::Step { count },
    };
    Ok(finish(backend, req, move |reply| match reply {
        Reply::Stepped(outcome) => Some(step_result(count, &outcome)),
        _ => None,
    }))
}

fn step_result(requested: u32, outcome: &StepOutcome) -> Value {
    let summary = if outcome.executed == requested {
        format!("Executed {} instruction(s).", outcome.executed)
    } else {
        format!(
            "Executed {} of {requested} instruction(s); a cartridge held the CPU halted.",
            outcome.executed
        )
    };
    let text = format!(
        "{summary}\n{}\nnext: {}",
        format_registers(&outcome.registers),
        format_line(&outcome.next)
    );
    structured_result(
        text,
        json!({
            "executed": outcome.executed,
            "registers": registers_json(&outcome.registers),
            "next": line_json(&outcome.next),
        }),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DisassembleArgs {
    #[serde(default)]
    vm: Option<String>,
    addr: Option<u16>,
    count: Option<u16>,
}

pub(super) fn dispatch_disassemble(
    backend: &mut dyn Backend,
    args: Value,
) -> Result<Value, RpcError> {
    let DisassembleArgs { vm, addr, count } = parse_args(args)?;
    let count = count.unwrap_or(DEFAULT_DISASSEMBLE_COUNT);
    if !(1..=MAX_DISASSEMBLE_COUNT).contains(&count) {
        return Err(invalid(&format!(
            "`count` must be 1..={MAX_DISASSEMBLE_COUNT}"
        )));
    }
    let req = Request {
        vm,
        action: Action::Disassemble { addr, count },
    };
    Ok(finish(backend, req, |reply| match reply {
        Reply::Disassembly(lines) => {
            let text = lines.iter().map(format_line).collect::<Vec<_>>().join("\n");
            let json_lines: Vec<Value> = lines.iter().map(line_json).collect();
            Some(structured_result(text, json!({"lines": json_lines})))
        }
        _ => None,
    }))
}

#[cfg(test)]
#[path = "debug_test.rs"]
mod tests;
