use coco_core::cart::Cartridge;
use coco_core::fdc::{DiskCart, dskreg};
use mc6809::{State, cc};

use super::*;
use crate::{AppParams, MachineConfig, ROMSource};

/// RAM the tests load their code into, clear of BASIC's own work areas.
const CODE: u16 = 0x4000;
/// `LDA #$12; LDB #$34; NOP`.
const PROGRAM: [u8; 5] = [0x86, 0x12, 0xC6, 0x34, 0x12];
/// CC with IRQ and FIRQ masked, so no interrupt runs between test steps.
const MASKED: u8 = cc::IRQ_MASK | cc::FIRQ_MASK;

/// Boots a default CoCo 3 from the installed `coco3.rom`, like
/// `control_test.rs`'s `boot()`.
fn boot() -> CocoApp {
    let rom_path = crate::installed_roms_dir().join(crate::rom_load::COCO3_ROM_FILE);
    let rom = std::fs::read(&rom_path)
        .expect("installed coco3.rom is required (first-run asset download)")
        .into_boxed_slice();
    CocoApp::new(
        MachineConfig::default(),
        rom,
        ROMSource::File(rom_path),
        AppParams::default(),
        crate::joy::SharedGamepad::without_backend(),
    )
}

/// A paused VM with [`PROGRAM`] at [`CODE`] and the PC on it.
fn paused_at_program() -> CocoApp {
    let mut app = boot();
    app.set_running(false);
    app.poke_bytes(CODE, &PROGRAM).unwrap();
    app.machine.cpu.pc = CODE;
    app.machine.cpu.cc = MASKED;
    app.machine.cpu.state = State::Running;
    app
}

/// A disk controller holding HALT* until a command raises DRQ, which none
/// will: halt-enable set in DSKREG, then DRQ cleared by a data-register read.
fn halting_disk_cart() -> DiskCart {
    const BLANK_ROM: [u8; 1] = [0];
    const DSKREG: u16 = 0xFF40;
    const WD1773_DATA: u16 = 0xFF4B;
    let mut cart = DiskCart::new(Box::new(BLANK_ROM));
    cart.write(DSKREG, dskreg::HALT_ENABLE);
    cart.read(WD1773_DATA);
    assert!(cart.halt_asserted());
    cart
}

fn line(addr: u16, bytes: &[u8], mnemonic: &str, operand: &str) -> DisasmLine {
    DisasmLine {
        addr,
        bytes: bytes.to_vec(),
        mnemonic: mnemonic.into(),
        operand: operand.into(),
    }
}

#[test]
fn cpu_registers_snapshots_the_live_cpu() {
    let mut app = boot();
    app.machine.cpu.set_d(0xBEEF);
    app.machine.cpu.y = 0x1234;
    let regs = app.cpu_registers();
    assert_eq!((regs.a, regs.b, regs.d()), (0xBE, 0xEF, 0xBEEF));
    assert_eq!(regs.y, 0x1234);
    assert_eq!(regs.pc, app.machine.cpu.pc);
    assert_eq!(regs.cycles, app.machine.cpu.cycles);
}

#[test]
fn set_cpu_registers_is_refused_while_running_and_changes_nothing() {
    let mut app = boot();
    let before = app.cpu_registers();
    let writes = RegisterWrites {
        x: Some(before.x.wrapping_add(1)),
        ..RegisterWrites::default()
    };
    assert_eq!(app.set_cpu_registers(&writes), Err(RUNNING_ERROR.into()));
    assert_eq!(app.cpu_registers(), before);
}

#[test]
fn set_cpu_registers_writes_named_registers_and_keeps_the_rest() {
    let mut app = paused_at_program();
    app.machine.cpu.y = 0x5555;
    let writes = RegisterWrites {
        a: Some(0x01),
        b: Some(0x02),
        x: Some(0x0400),
        u: Some(0x3000),
        pc: Some(0x6000),
        dp: Some(0x20),
        ..RegisterWrites::default()
    };
    let regs = app.set_cpu_registers(&writes).unwrap();
    assert_eq!(
        (regs.a, regs.b, regs.x, regs.u, regs.pc, regs.dp),
        (0x01, 0x02, 0x0400, 0x3000, 0x6000, 0x20)
    );
    assert_eq!(regs.y, 0x5555);
    assert_eq!(regs.cc, MASKED);
    assert_eq!(regs, app.cpu_registers());
}

#[test]
fn set_cpu_registers_loads_s_the_way_the_registers_panel_does() {
    let mut app = paused_at_program();
    app.machine.cpu.nmi_armed = false;
    let writes = RegisterWrites {
        s: Some(0x7E00),
        ..RegisterWrites::default()
    };
    app.set_cpu_registers(&writes).unwrap();
    assert_eq!(app.machine.cpu.s, 0x7E00);
    assert!(app.machine.cpu.nmi_armed);
}

#[test]
fn set_cpu_registers_applies_flag_masks_after_cc() {
    let mut app = paused_at_program();
    let writes = RegisterWrites {
        cc: Some(cc::ENTIRE | cc::ZERO),
        cc_set: cc::CARRY,
        cc_clear: cc::ZERO,
        ..RegisterWrites::default()
    };
    let regs = app.set_cpu_registers(&writes).unwrap();
    assert_eq!(regs.cc, cc::ENTIRE | cc::CARRY);
}

#[test]
fn step_cpu_is_refused_while_running() {
    let mut app = boot();
    let pc = app.machine.cpu.pc;
    assert_eq!(app.step_cpu(1), Err(RUNNING_ERROR.into()));
    assert_eq!(app.machine.cpu.pc, pc);
}

#[test]
fn step_cpu_executes_count_instructions_and_disassembles_the_next() {
    let mut app = paused_at_program();
    let outcome = app.step_cpu(2).unwrap();
    assert_eq!(outcome.executed, 2);
    assert_eq!((outcome.registers.a, outcome.registers.b), (0x12, 0x34));
    assert_eq!(outcome.registers.pc, CODE + 4);
    assert_eq!(outcome.next, line(CODE + 4, &[0x12], "NOP", ""));
    assert!(!app.running, "step must leave the VM paused");
}

#[test]
fn step_cpu_on_a_syncing_cpu_burns_idle_cycles_without_moving_pc() {
    let mut app = paused_at_program();
    app.machine.cpu.state = State::Syncing;
    let cycles = app.machine.cpu.cycles;
    let outcome = app.step_cpu(1).unwrap();
    assert_eq!(outcome.executed, 1);
    assert_eq!(outcome.registers.pc, CODE);
    assert_eq!(outcome.registers.cycles, cycles + 1);
}

#[test]
fn step_cpu_gives_up_after_the_halt_cycle_cap_with_nothing_executed() {
    let mut app = paused_at_program();
    app.machine.insert_cartridge(halting_disk_cart());
    let outcome = app.step_cpu(1).unwrap();
    assert_eq!(outcome.executed, 0);
    assert_eq!(outcome.registers.pc, CODE);
    assert_eq!(outcome.next, line(CODE, &[0x86, 0x12], "LDA", "#$12"));
}

#[test]
fn disassemble_at_lists_from_an_address() {
    let app = paused_at_program();
    assert_eq!(
        app.disassemble_at(Some(CODE), 3),
        [
            line(CODE, &[0x86, 0x12], "LDA", "#$12"),
            line(CODE + 2, &[0xC6, 0x34], "LDB", "#$34"),
            line(CODE + 4, &[0x12], "NOP", ""),
        ]
    );
}

#[test]
fn disassemble_at_defaults_to_the_pc() {
    let mut app = paused_at_program();
    app.machine.cpu.pc = CODE + 2;
    let lines = app.disassemble_at(None, 1);
    assert_eq!(lines, [line(CODE + 2, &[0xC6, 0x34], "LDB", "#$34")]);
}

#[test]
fn disassemble_at_wraps_past_ffff() {
    let app = boot();
    let lines = app.disassemble_at(Some(0xFFFF), 2);
    let first_len = lines[0].bytes.len() as u16;
    assert_eq!(lines[1].addr, 0xFFFF_u16.wrapping_add(first_len));
}
