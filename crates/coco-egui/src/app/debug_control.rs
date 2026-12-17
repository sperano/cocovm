//! Per-VM handlers for the debugger tools: `get_registers`,
//! `set_registers`, `step` and `disassemble`.
//!
//! Reads (`get_registers`, `disassemble`) work while the VM runs: they take a
//! snapshot between frames and read memory through the side-effect-free
//! `SystemBus::peek`. Writes (`set_registers`, `step`) are refused while the
//! VM runs instead of pausing it: a register written between two frames of a
//! running program is overwritten or acted on before the caller can look
//! again, and a pause the caller did not ask for would outlive the call. The
//! debugger window's own editors and Step buttons follow the same rule.

use coco_core::{Machine, StepKind};
use mc6809::disasm::disassemble;

use crate::CocoApp;
use crate::control::{CpuRegisters, DisasmLine, RegisterWrites, StepOutcome};

/// Why a running VM refuses `set_registers` and `step`.
pub(crate) const RUNNING_ERROR: &str = "VM is running; call set_running with running false first";

/// Most cartridge HALT cycles one `step` call sits through before it
/// returns with fewer CPU units than asked: the debugger's own Step In cap,
/// so a cartridge that never releases HALT can't hang the UI thread.
const MAX_HALT_CYCLES_PER_STEP: u32 = 2_000_000;

impl CocoApp {
    /// `get_registers`.
    pub(crate) fn cpu_registers(&self) -> CpuRegisters {
        CpuRegisters::capture(&self.machine.cpu)
    }

    /// `set_registers`: apply `writes` to a paused VM and return the result.
    pub(crate) fn set_cpu_registers(
        &mut self,
        writes: &RegisterWrites,
    ) -> Result<CpuRegisters, String> {
        if self.running {
            return Err(RUNNING_ERROR.to_string());
        }
        apply_writes(&mut self.machine.cpu, writes);
        Ok(self.cpu_registers())
    }

    /// `step`: execute `count` CPU units on a paused VM, ignoring
    /// breakpoints, as the debugger's Step In does.
    pub(crate) fn step_cpu(&mut self, count: u32) -> Result<StepOutcome, String> {
        if self.running {
            return Err(RUNNING_ERROR.to_string());
        }
        let executed = step_units(&mut self.machine, count);
        let pc = self.machine.cpu.pc;
        Ok(StepOutcome {
            executed,
            registers: self.cpu_registers(),
            next: disassemble_one(&self.machine, pc),
        })
    }

    /// `disassemble`: `count` instructions from `addr` (the PC when `None`),
    /// wrapping past $FFFF.
    pub(crate) fn disassemble_at(&self, addr: Option<u16>, count: u16) -> Vec<DisasmLine> {
        let mut addr = addr.unwrap_or(self.machine.cpu.pc);
        let mut lines = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let line = disassemble_one(&self.machine, addr);
            addr = addr.wrapping_add(line.bytes.len() as u16);
            lines.push(line);
        }
        lines
    }
}

/// Write each register `writes` names. S goes through `load_s`, as the
/// Registers panel's editor does, so a debugger write arms NMI like the
/// program's own stack setup would.
fn apply_writes(cpu: &mut mc6809::MC6809, writes: &RegisterWrites) {
    let RegisterWrites {
        a,
        b,
        x,
        y,
        u,
        s,
        pc,
        dp,
        cc,
        cc_set,
        cc_clear,
    } = *writes;
    cpu.a = a.unwrap_or(cpu.a);
    cpu.b = b.unwrap_or(cpu.b);
    cpu.x = x.unwrap_or(cpu.x);
    cpu.y = y.unwrap_or(cpu.y);
    cpu.u = u.unwrap_or(cpu.u);
    if let Some(s) = s {
        cpu.load_s(s);
    }
    cpu.pc = pc.unwrap_or(cpu.pc);
    cpu.dp = dp.unwrap_or(cpu.dp);
    cpu.cc = (cc.unwrap_or(cpu.cc) | cc_set) & !cc_clear;
}

/// Execute up to `count` CPU units, skipping cartridge HALT cycles (at most
/// [`MAX_HALT_CYCLES_PER_STEP`] of them). Returns the units executed.
fn step_units(machine: &mut Machine, count: u32) -> u32 {
    let mut executed = 0;
    let mut halt_cycles = 0;
    while executed < count && halt_cycles < MAX_HALT_CYCLES_PER_STEP {
        match machine.step_instruction().kind {
            StepKind::Instruction { .. } => executed += 1,
            StepKind::HaltCycle => halt_cycles += 1,
        }
    }
    executed
}

pub(super) fn disassemble_one(machine: &Machine, addr: u16) -> DisasmLine {
    let insn = disassemble(&mut |a| machine.bus.peek(a), addr);
    let bytes = (0..u16::from(insn.len))
        .map(|offset| machine.bus.peek(addr.wrapping_add(offset)))
        .collect();
    DisasmLine {
        addr,
        bytes,
        mnemonic: insn.mnemonic.to_string(),
        operand: insn.operand,
    }
}

#[cfg(test)]
#[path = "debug_control_test.rs"]
mod tests;
