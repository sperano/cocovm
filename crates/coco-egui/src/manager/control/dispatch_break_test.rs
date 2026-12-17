//! `dispatch_control` and pending-resolution coverage of the breakpoint,
//! watchpoint and trace actions, and of `run_until_break`'s deferred reply.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use eframe::egui;
use mc6809::cc;

use crate::control::{
    Action, AddrSpan, BreakpointInfo, DebugPoints, Reply, Response, StopCause, WatchAccess,
};

use super::ManagerApp;
use super::tests::{dispatch, manager, running_entry};

/// RAM the tests load their code into, clear of BASIC's own work areas.
const CODE: u16 = 0x4000;
/// `NOP; NOP; NOP`.
const NOPS: [u8; 3] = [0x12, 0x12, 0x12];
/// A field budget no test here reaches.
const MANY_FIELDS: u32 = 100;

fn reply(app: &mut ManagerApp, action: Action) -> Response {
    dispatch(app, "live", action)
        .try_recv()
        .expect("immediate reply")
}

fn run_until_break(max_instructions: Option<u64>) -> Action {
    Action::RunUntilBreak {
        max_fields: MANY_FIELDS,
        max_instructions,
        fast_forward: false,
    }
}

/// A manager whose one VM, `live`, is paused on [`NOPS`] at [`CODE`].
fn paused_at_nops() -> ManagerApp {
    let mut app = manager(vec![running_entry("live")]);
    let vm = app.vm_mut(0);
    vm.set_running(false);
    vm.poke_bytes(CODE, &NOPS).unwrap();
    vm.machine.cpu.pc = CODE;
    vm.machine.cpu.cc = cc::IRQ_MASK | cc::FIRQ_MASK;
    app
}

#[test]
fn breakpoint_actions_answer_while_the_vm_runs() {
    let mut app = manager(vec![running_entry("live")]);
    let set = Action::SetBreakpoint {
        addr: 0xC000,
        enabled: true,
    };
    let expected = DebugPoints {
        breakpoints: vec![BreakpointInfo {
            addr: 0xC000,
            enabled: true,
            hits: 0,
        }],
        watchpoints: vec![],
    };
    assert_eq!(
        reply(&mut app, set),
        Response::Ok(Reply::DebugPoints(expected.clone()))
    );
    assert_eq!(
        reply(&mut app, Action::ListBreakpoints),
        Response::Ok(Reply::DebugPoints(expected))
    );
    assert!(app.vm_mut(0).running, "editing breakpoints does not pause");
}

#[test]
fn breakpoint_actions_accept_a_suspended_vm_whose_window_is_open() {
    let mut app = manager(vec![running_entry("live")]);
    app.vm_mut(0).set_running(false);
    app.entries[0].suspended = true;
    let span = AddrSpan {
        addr: 0x0400,
        len: 1,
    };
    let set = Action::SetWatchpoint {
        span,
        access: WatchAccess::Write,
    };
    let Response::Ok(Reply::DebugPoints(points)) = reply(&mut app, set) else {
        panic!("expected the debug points");
    };
    assert_eq!(points.watchpoints.len(), 1);
    assert_eq!(
        reply(
            &mut app,
            Action::SetTrace {
                enabled: true,
                clear: false
            }
        ),
        Response::Ok(Reply::Done)
    );
    let Response::Ok(Reply::Trace(dump)) = reply(&mut app, Action::GetTrace { count: 1 }) else {
        panic!("expected the trace");
    };
    assert!(dump.enabled);
}

#[test]
fn a_failing_clear_replies_with_its_error() {
    let mut app = manager(vec![running_entry("live")]);
    assert_eq!(
        reply(&mut app, Action::ClearBreakpoint { addr: Some(0xC000) }),
        Response::Err("no breakpoint at $C000".into())
    );
    let span = Some(AddrSpan {
        addr: 0x0400,
        len: 2,
    });
    assert_eq!(
        reply(&mut app, Action::ClearWatchpoint { span }),
        Response::Err("no watchpoint in $0400-$0401".into())
    );
}

#[test]
fn every_debugger_action_rejects_a_vm_without_a_window() {
    let mut entry = running_entry("live");
    entry.suspended = true;
    entry.vm = None;
    let mut app = manager(vec![entry]);
    let span = AddrSpan { addr: 0, len: 1 };
    for action in [
        Action::SetBreakpoint {
            addr: 0,
            enabled: true,
        },
        Action::ClearBreakpoint { addr: None },
        Action::ListBreakpoints,
        Action::SetWatchpoint {
            span,
            access: WatchAccess::Read,
        },
        Action::ClearWatchpoint { span: None },
        Action::SetTrace {
            enabled: true,
            clear: false,
        },
        Action::GetTrace { count: 1 },
        run_until_break(None),
    ] {
        let Response::Err(error) = reply(&mut app, action) else {
            panic!("expected an error");
        };
        assert_eq!(
            error.message,
            "VM 'live' is not running; call start_vm first"
        );
    }
}

#[test]
fn run_until_break_refuses_a_suspended_vm() {
    let mut app = manager(vec![running_entry("live")]);
    app.vm_mut(0).set_running(false);
    app.entries[0].suspended = true;
    let Response::Err(error) = reply(&mut app, run_until_break(None)) else {
        panic!("expected an error");
    };
    assert_eq!(
        error.message,
        "VM 'live' is not running; call start_vm first"
    );
    assert!(!app.vm_mut(0).running);
}

/// Dispatch `run_until_break` on [`paused_at_nops`]' VM and check it is
/// deferred with the VM resumed.
fn start_run(app: &mut ManagerApp, max_instructions: Option<u64>) -> mpsc::Receiver<Response> {
    let rx = dispatch(app, "live", run_until_break(max_instructions));
    assert_eq!(app.pending.len(), 1, "the reply is deferred");
    assert!(app.vm_mut(0).running, "the run resumes the VM");
    rx
}

#[test]
fn run_until_break_replies_with_the_breakpoint_that_stopped_it() {
    let mut app = paused_at_nops();
    let stop_at = CODE + 2;
    app.vm_mut(0).set_breakpoint(stop_at, true);
    let rx = start_run(&mut app, None);

    app.vm_mut(0).run_fields(1);
    app.resolve_control_pending(&egui::Context::default());

    let Response::Ok(Reply::Break(outcome)) = rx.try_recv().expect("reply sent") else {
        panic!("expected a break outcome");
    };
    assert_eq!(outcome.reason, StopCause::Breakpoint(stop_at));
    assert_eq!(outcome.registers.pc, stop_at);
    assert_eq!(outcome.next.addr, stop_at);
    assert!(app.pending.is_empty());
    assert!(!app.vm_mut(0).running, "the VM stays paused");
}

#[test]
fn run_until_break_replies_with_its_instruction_limit() {
    let mut app = paused_at_nops();
    let rx = start_run(&mut app, Some(1));

    app.vm_mut(0).run_fields(1);
    app.resolve_control_pending(&egui::Context::default());

    let Response::Ok(Reply::Break(outcome)) = rx.try_recv().expect("reply sent") else {
        panic!("expected a break outcome");
    };
    assert_eq!(outcome.reason, StopCause::InstructionLimit);
    assert_eq!(outcome.registers.pc, CODE + 1);
}

#[test]
fn run_until_break_reports_a_pause_from_elsewhere() {
    let mut app = paused_at_nops();
    let rx = start_run(&mut app, None);

    let pause = reply(&mut app, Action::SetRunning { running: false });
    assert_eq!(pause, Response::Ok(Reply::Done));
    app.resolve_control_pending(&egui::Context::default());

    let Response::Ok(Reply::Break(outcome)) = rx.try_recv().expect("reply sent") else {
        panic!("expected a break outcome");
    };
    assert_eq!(outcome.reason, StopCause::Paused);
}

#[test]
fn a_second_run_until_break_is_refused_while_one_waits() {
    let mut app = paused_at_nops();
    let _first = start_run(&mut app, None);
    assert_eq!(
        reply(&mut app, run_until_break(None)),
        Response::Err(crate::debugger::BREAK_RUN_BUSY_ERROR.into())
    );
    assert_eq!(app.pending.len(), 1, "the first request is unaffected");
}

#[test]
fn a_finished_run_until_break_releases_its_limits() {
    let mut app = paused_at_nops();
    let _rx = start_run(&mut app, Some(1));
    app.vm_mut(0).run_fields(1);
    app.resolve_control_pending(&egui::Context::default());

    assert_eq!(
        app.vm_mut(0).debugger.start_break_run(MANY_FIELDS, None),
        Ok(()),
        "no run is left in progress"
    );
}

#[test]
fn a_timed_out_run_until_break_releases_its_limits_and_leaves_the_vm_running() {
    let mut app = paused_at_nops();
    let rx = start_run(&mut app, None);
    app.pending[0].deadline = Instant::now() - Duration::from_secs(1);

    app.resolve_control_pending(&egui::Context::default());

    assert_eq!(
        rx.try_recv().expect("reply sent"),
        Response::Err("timed out waiting for a debugger stop".into())
    );
    let vm = app.vm_mut(0);
    assert!(vm.running);
    assert_eq!(vm.debugger.start_break_run(MANY_FIELDS, None), Ok(()));
}

#[test]
fn an_abandoned_run_until_break_releases_its_limits() {
    let mut app = paused_at_nops();
    let _rx = start_run(&mut app, None);
    app.pending[0].reply.abandon_for_test();

    app.resolve_control_pending(&egui::Context::default());

    assert!(app.pending.is_empty());
    assert_eq!(
        app.vm_mut(0).debugger.start_break_run(MANY_FIELDS, None),
        Ok(())
    );
}

#[test]
fn a_fast_forward_run_until_break_owns_its_run() {
    let mut app = paused_at_nops();
    let action = Action::RunUntilBreak {
        max_fields: MANY_FIELDS,
        max_instructions: None,
        fast_forward: true,
    };
    let _rx = dispatch(&mut app, "live", action);
    assert_eq!(app.pending.len(), 1);
    assert!(app.pending[0].fast_forward, "the request owns the run");
    assert!(app.vm_mut(0).is_fast_forwarding());
}
