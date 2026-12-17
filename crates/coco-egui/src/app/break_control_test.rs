use coco_core::debug::{StopReason, WatchKind};
use mc6809::{State, cc};

use super::*;
use crate::debugger::BREAK_RUN_BUSY_ERROR;
use crate::{AppParams, MachineConfig, ROMSource};

/// RAM the tests load their code into, clear of BASIC's own work areas.
const CODE: u16 = 0x4000;
/// The address [`PROGRAM`]'s `STA` writes.
const STORE: u16 = 0x5000;
/// `LDA #$12; STA $5000; NOP; NOP`.
const PROGRAM: [u8; 7] = [0x86, 0x12, 0xB7, 0x50, 0x00, 0x12, 0x12];
/// Where each instruction of [`PROGRAM`] starts.
const LDA_AT: u16 = CODE;
const STA_AT: u16 = CODE + 2;
const FIRST_NOP_AT: u16 = CODE + 5;
const SECOND_NOP_AT: u16 = CODE + 6;
/// CC with IRQ and FIRQ masked, so no interrupt runs inside the program.
const MASKED: u8 = cc::IRQ_MASK | cc::FIRQ_MASK;
/// A field budget no test here reaches.
const MANY_FIELDS: u32 = 100;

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

fn breakpoint(addr: u16, enabled: bool, hits: u64) -> BreakpointInfo {
    BreakpointInfo {
        addr,
        enabled,
        hits,
    }
}

fn range(addr: u16, len: u32, read: bool, write: bool, enabled: bool) -> WatchRange {
    WatchRange {
        addr,
        len,
        read,
        write,
        enabled,
        hits: 0,
    }
}

#[test]
fn breakpoints_list_by_address_with_their_enabled_flag() {
    let mut app = boot();
    app.set_breakpoint(0xC010, true);
    let points = app.set_breakpoint(0xC000, false);
    assert_eq!(
        points.breakpoints,
        vec![breakpoint(0xC000, false, 0), breakpoint(0xC010, true, 0)]
    );
    assert!(points.watchpoints.is_empty());
    assert_eq!(app.debug_points(), points);
}

#[test]
fn clearing_a_breakpoint_removes_only_that_one() {
    let mut app = boot();
    app.set_breakpoint(0xC000, true);
    app.set_breakpoint(0xC010, true);
    let points = app.clear_breakpoint(Some(0xC000)).unwrap();
    assert_eq!(points.breakpoints, vec![breakpoint(0xC010, true, 0)]);
}

#[test]
fn clearing_a_missing_breakpoint_is_an_error() {
    let mut app = boot();
    assert_eq!(
        app.clear_breakpoint(Some(0xC000)),
        Err("no breakpoint at $C000".to_string())
    );
}

#[test]
fn clearing_every_breakpoint_leaves_the_watchpoints() {
    let mut app = boot();
    app.set_breakpoint(0xC000, true);
    app.set_breakpoint(0xC010, true);
    let span = AddrSpan {
        addr: STORE,
        len: 1,
    };
    app.set_watchpoint(span, WatchAccess::Write);
    let points = app.clear_breakpoint(None).unwrap();
    assert!(points.breakpoints.is_empty());
    assert_eq!(points.watchpoints, vec![range(STORE, 1, false, true, true)]);
}

#[test]
fn watchpoints_merge_consecutive_addresses_with_the_same_settings() {
    let mut app = boot();
    app.set_watchpoint(
        AddrSpan {
            addr: 0x0400,
            len: 3,
        },
        WatchAccess::Write,
    );
    app.set_watchpoint(
        AddrSpan {
            addr: 0x0403,
            len: 2,
        },
        WatchAccess::Read,
    );
    app.set_watchpoint(
        AddrSpan {
            addr: 0x0406,
            len: 1,
        },
        WatchAccess::Read,
    );
    let points = app.set_watchpoint(
        AddrSpan {
            addr: 0x0410,
            len: 1,
        },
        WatchAccess::ReadWrite,
    );
    assert_eq!(
        points.watchpoints,
        vec![
            range(0x0400, 3, false, true, true),
            range(0x0403, 2, true, false, true),
            range(0x0406, 1, true, false, true),
            range(0x0410, 1, true, true, true),
        ]
    );
}

#[test]
fn a_disabled_address_splits_a_watch_range() {
    let mut app = boot();
    app.set_watchpoint(
        AddrSpan {
            addr: 0x0400,
            len: 4,
        },
        WatchAccess::Write,
    );
    app.debugger
        .core_mut()
        .set_watchpoint_enabled(0x0402, false);
    assert_eq!(
        app.debug_points().watchpoints,
        vec![
            range(0x0400, 2, false, true, true),
            range(0x0402, 1, false, true, false),
            range(0x0403, 1, false, true, true),
        ]
    );
}

#[test]
fn a_watch_range_sums_the_hits_of_its_addresses() {
    let mut app = paused_at_program();
    // The two NOPs' opcode fetches trip one address each.
    let nops = AddrSpan {
        addr: FIRST_NOP_AT,
        len: 2,
    };
    app.set_watchpoint(nops, WatchAccess::Read);
    for _ in 0..2 {
        app.start_break_run(MANY_FIELDS, None, false).unwrap();
        app.run_fields(1);
        app.debugger.end_break_run();
    }
    assert_eq!(app.machine.cpu.pc, SECOND_NOP_AT + 1);
    let points = app.debug_points();
    assert_eq!(points.watchpoints.len(), 1);
    assert_eq!(points.watchpoints[0].hits, 2);
}

#[test]
fn resetting_a_watched_address_takes_the_new_access() {
    let mut app = boot();
    app.set_watchpoint(
        AddrSpan {
            addr: STORE,
            len: 1,
        },
        WatchAccess::Write,
    );
    let points = app.set_watchpoint(
        AddrSpan {
            addr: STORE,
            len: 1,
        },
        WatchAccess::Read,
    );
    assert_eq!(points.watchpoints, vec![range(STORE, 1, true, false, true)]);
}

#[test]
fn setting_a_disabled_watchpoint_again_enables_it() {
    let mut app = boot();
    let store = AddrSpan {
        addr: STORE,
        len: 1,
    };
    app.set_watchpoint(store, WatchAccess::Write);
    app.debugger.core_mut().set_watchpoint_enabled(STORE, false);
    let points = app.set_watchpoint(store, WatchAccess::Write);
    assert_eq!(points.watchpoints, vec![range(STORE, 1, false, true, true)]);
}

#[test]
fn clearing_a_watch_span_removes_only_the_addresses_inside_it() {
    let mut app = boot();
    app.set_watchpoint(
        AddrSpan {
            addr: 0x0400,
            len: 4,
        },
        WatchAccess::Write,
    );
    let points = app
        .clear_watchpoint(Some(AddrSpan {
            addr: 0x0401,
            len: 2,
        }))
        .unwrap();
    assert_eq!(
        points.watchpoints,
        vec![
            range(0x0400, 1, false, true, true),
            range(0x0403, 1, false, true, true),
        ]
    );
}

#[test]
fn clearing_a_span_with_no_watchpoint_is_an_error() {
    let mut app = boot();
    app.set_watchpoint(
        AddrSpan {
            addr: 0x0400,
            len: 1,
        },
        WatchAccess::Write,
    );
    assert_eq!(
        app.clear_watchpoint(Some(AddrSpan {
            addr: 0x1000,
            len: 16
        })),
        Err("no watchpoint in $1000-$100F".to_string())
    );
}

#[test]
fn clearing_every_watchpoint_leaves_the_breakpoints() {
    let mut app = boot();
    app.set_breakpoint(0xC000, true);
    app.set_watchpoint(
        AddrSpan {
            addr: 0x0400,
            len: 4,
        },
        WatchAccess::Write,
    );
    let points = app.clear_watchpoint(None).unwrap();
    assert!(points.watchpoints.is_empty());
    assert_eq!(points.breakpoints, vec![breakpoint(0xC000, true, 0)]);
}

#[test]
fn a_break_run_stops_at_a_breakpoint_before_its_instruction() {
    let mut app = paused_at_program();
    app.set_breakpoint(FIRST_NOP_AT, true);
    app.start_break_run(MANY_FIELDS, None, false).unwrap();
    assert!(app.is_running(), "the run resumes a paused VM");

    app.run_fields(1);

    assert!(!app.is_running());
    assert_eq!(app.machine.cpu.pc, FIRST_NOP_AT);
    assert_eq!(
        app.debugger.take_stop(),
        Some(StopCause::Breakpoint(FIRST_NOP_AT))
    );
    assert_eq!(app.debug_points().breakpoints[0].hits, 1);
}

#[test]
fn a_break_run_stops_after_the_instruction_that_trips_a_watchpoint() {
    let mut app = paused_at_program();
    app.set_watchpoint(
        AddrSpan {
            addr: STORE,
            len: 1,
        },
        WatchAccess::Write,
    );
    app.start_break_run(MANY_FIELDS, None, false).unwrap();

    app.run_fields(1);

    assert!(!app.is_running());
    assert_eq!(app.machine.cpu.pc, FIRST_NOP_AT);
    let stop = StopCause::Watchpoint {
        addr: STORE,
        kind: WatchKind::Write,
    };
    assert_eq!(app.debugger.take_stop(), Some(stop));
}

#[test]
fn a_break_run_stops_when_its_instructions_run_out() {
    let mut app = paused_at_program();
    app.start_break_run(MANY_FIELDS, Some(2), false).unwrap();

    app.run_fields(1);

    assert!(!app.is_running());
    assert_eq!(app.machine.cpu.pc, FIRST_NOP_AT);
    assert_eq!(app.debugger.take_stop(), Some(StopCause::InstructionLimit));
}

#[test]
fn a_field_ending_on_the_last_instruction_counts_before_the_run_stops() {
    // Two identical boots: the first measures the steps left in the
    // current field, the second gets exactly that many.
    let mut probe = boot();
    let (reason, field_steps) = probe
        .debugger
        .core_mut()
        .run_until_counted(&mut probe.machine, u64::MAX);
    assert_eq!(reason, StopReason::FieldComplete);
    let mut app = boot();
    let before = app.fields_run;
    app.start_break_run(MANY_FIELDS, Some(field_steps), false)
        .unwrap();

    app.run_fields(2);

    assert!(!app.is_running());
    assert_eq!(app.fields_run, before + 1);
    assert_eq!(app.debugger.take_stop(), Some(StopCause::InstructionLimit));
}

#[test]
fn a_break_run_parked_on_a_breakpoint_runs_its_instruction_first() {
    let mut app = paused_at_program();
    app.set_breakpoint(LDA_AT, true);
    app.start_break_run(MANY_FIELDS, Some(1), false).unwrap();

    app.run_fields(1);

    assert_eq!(app.machine.cpu.pc, STA_AT);
    assert_eq!(app.debugger.take_stop(), Some(StopCause::InstructionLimit));
}

#[test]
fn a_break_run_stops_after_its_last_field_and_counts_it() {
    const FIELDS: u32 = 2;
    let mut app = boot();
    let before = app.fields_run;
    app.start_break_run(FIELDS, None, false).unwrap();

    app.run_fields(5);

    assert!(!app.is_running());
    assert_eq!(app.fields_run, before + u64::from(FIELDS));
    assert_eq!(app.debugger.take_stop(), Some(StopCause::FieldLimit));
}

#[test]
fn a_second_break_run_is_refused_and_leaves_the_vm_as_it_was() {
    let mut app = paused_at_program();
    app.start_break_run(MANY_FIELDS, None, false).unwrap();
    app.set_running(false);
    assert_eq!(
        app.start_break_run(MANY_FIELDS, None, false),
        Err(BREAK_RUN_BUSY_ERROR.to_string())
    );
    assert!(!app.is_running());
}

#[test]
fn a_fast_forward_break_run_runs_its_fields_unthrottled() {
    let mut app = paused_at_program();
    app.start_break_run(MANY_FIELDS, None, true).unwrap();
    assert!(app.is_running());
    assert!(app.is_fast_forwarding());
}

#[test]
fn a_fast_forward_break_run_is_refused_while_another_fast_forward_runs() {
    let mut app = boot();
    app.start_fast_forward(app.fields_run + 10, None).unwrap();
    assert_eq!(
        app.start_break_run(MANY_FIELDS, None, true),
        Err(FAST_FORWARD_BUSY_ERROR.to_string())
    );
    assert_eq!(
        app.debugger.start_break_run(MANY_FIELDS, None),
        Ok(()),
        "the refused call started no break run"
    );
}

#[test]
fn break_outcome_reports_the_registers_and_next_instruction() {
    let mut app = paused_at_program();
    app.machine.cpu.pc = FIRST_NOP_AT;
    let outcome = app.break_outcome(StopCause::FieldLimit);
    assert_eq!(outcome.reason, StopCause::FieldLimit);
    assert_eq!(outcome.registers, app.cpu_registers());
    assert_eq!(outcome.next.addr, FIRST_NOP_AT);
    assert_eq!(outcome.next.mnemonic, "NOP");
}

#[test]
fn the_trace_records_each_instruction_and_returns_the_newest_oldest_first() {
    let mut app = paused_at_program();
    app.set_trace(true, false);
    app.start_break_run(MANY_FIELDS, Some(3), false).unwrap();
    app.run_fields(1);

    let all = app.trace_dump(MAX_TRACE_PCS);
    assert!(all.enabled);
    let pcs: Vec<u16> = all.entries.iter().map(|entry| entry.pc).collect();
    assert_eq!(pcs, vec![LDA_AT, STA_AT, FIRST_NOP_AT]);
    assert_eq!(all.entries[1].a, 0x12, "registers before the STA");

    let newest: Vec<u16> = app.trace_dump(2).entries.iter().map(|e| e.pc).collect();
    assert_eq!(newest, vec![STA_AT, FIRST_NOP_AT]);
}

/// More entries than [`PROGRAM`] retires.
const MAX_TRACE_PCS: u16 = 16;

#[test]
fn turning_the_trace_off_keeps_it_unless_cleared() {
    let mut app = paused_at_program();
    app.set_trace(true, false);
    app.start_break_run(MANY_FIELDS, Some(1), false).unwrap();
    app.run_fields(1);
    app.debugger.end_break_run();

    app.set_trace(false, false);
    let kept = app.trace_dump(MAX_TRACE_PCS);
    assert!(!kept.enabled);
    assert_eq!(kept.entries.len(), 1);

    app.start_break_run(MANY_FIELDS, Some(1), false).unwrap();
    app.run_fields(1);
    assert_eq!(app.machine.cpu.pc, FIRST_NOP_AT);
    assert_eq!(
        app.trace_dump(MAX_TRACE_PCS).entries.len(),
        1,
        "nothing is recorded while off"
    );

    app.set_trace(true, true);
    let cleared = app.trace_dump(MAX_TRACE_PCS);
    assert!(cleared.enabled);
    assert!(cleared.entries.is_empty());
}
