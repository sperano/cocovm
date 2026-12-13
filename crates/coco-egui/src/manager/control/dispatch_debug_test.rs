//! `dispatch_control` coverage of the debugger actions: which VMs each one
//! accepts, and the running-VM refusal of the writes.

use crate::app::RUNNING_ERROR;
use crate::control::{Action, RegisterWrites, Reply, Response};

use super::tests::{dispatch, manager, running_entry};

fn reply(app: &mut super::ManagerApp, action: Action) -> Response {
    dispatch(app, "live", action)
        .try_recv()
        .expect("immediate reply")
}

#[test]
fn get_registers_and_disassemble_answer_while_the_vm_runs() {
    let mut app = manager(vec![running_entry("live")]);
    let pc = app.entries[0].vm.as_ref().unwrap().machine.cpu.pc;

    let Response::Ok(Reply::Registers(regs)) = reply(&mut app, Action::GetRegisters) else {
        panic!("expected registers");
    };
    assert_eq!(regs.pc, pc);

    let action = Action::Disassemble {
        addr: None,
        count: 2,
    };
    let Response::Ok(Reply::Disassembly(lines)) = reply(&mut app, action) else {
        panic!("expected a disassembly");
    };
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].addr, pc);
}

#[test]
fn set_registers_and_step_are_refused_while_the_vm_runs() {
    let mut app = manager(vec![running_entry("live")]);
    let writes = RegisterWrites {
        x: Some(0x1234),
        ..RegisterWrites::default()
    };
    for action in [Action::SetRegisters { writes }, Action::Step { count: 1 }] {
        assert_eq!(reply(&mut app, action), Response::Err(RUNNING_ERROR.into()));
    }
}

#[test]
fn set_registers_and_step_act_on_a_paused_vm() {
    let mut app = manager(vec![running_entry("live")]);
    let vm = app.entries[0].vm.as_mut().unwrap();
    vm.set_running(false);
    vm.poke_bytes(0x4000, &[0x12]).unwrap();
    let writes = RegisterWrites {
        pc: Some(0x4000),
        cc: Some(mc6809::cc::IRQ_MASK | mc6809::cc::FIRQ_MASK),
        ..RegisterWrites::default()
    };

    let Response::Ok(Reply::Registers(regs)) = reply(&mut app, Action::SetRegisters { writes })
    else {
        panic!("expected registers");
    };
    assert_eq!(regs.pc, 0x4000);

    let Response::Ok(Reply::Stepped(outcome)) = reply(&mut app, Action::Step { count: 1 }) else {
        panic!("expected a step outcome");
    };
    assert_eq!(outcome.executed, 1);
    assert_eq!(outcome.registers.pc, 0x4001);
}

#[test]
fn debugger_actions_reject_a_suspended_vm() {
    let mut entry = running_entry("live");
    entry.suspended = true;
    entry.vm = None;
    let mut app = manager(vec![entry]);
    for action in [
        Action::GetRegisters,
        Action::SetRegisters {
            writes: RegisterWrites::default(),
        },
        Action::Step { count: 1 },
        Action::Disassemble {
            addr: None,
            count: 1,
        },
    ] {
        let Response::Err(error) = reply(&mut app, action) else {
            panic!("expected suspended VM error");
        };
        assert_eq!(
            error.message,
            "VM 'live' is not running; call start_vm first"
        );
    }
}
