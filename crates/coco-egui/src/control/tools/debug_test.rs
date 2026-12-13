use mc6809::State;
use serde_json::{Value, json};

use super::*;
use crate::control::Cpu;
use crate::control::tools::{MockBackend, UNEXPECTED_REPLY, call};

/// `call` as a protocol 2025-06-18 client sees it.
const STRUCTURED: bool = true;

fn call_tool(mock: &mut MockBackend, name: &str, arguments: Value) -> Value {
    call(
        mock,
        json!({"name": name, "arguments": arguments}),
        STRUCTURED,
    )
    .unwrap()
}

fn call_err(name: &str, arguments: Value) -> RpcError {
    let mut mock = MockBackend::new(vec![]);
    let err = call(
        &mut mock,
        json!({"name": name, "arguments": arguments}),
        STRUCTURED,
    )
    .unwrap_err();
    assert!(mock.calls.is_empty(), "{name} must not reach the backend");
    err
}

fn text(result: &Value) -> &str {
    result["content"][0]["text"].as_str().unwrap()
}

fn sample_registers() -> CpuRegisters {
    CpuRegisters {
        cpu: Cpu::MC6809,
        a: 0x12,
        b: 0x34,
        x: 0x0400,
        y: 0x1000,
        u: 0x2000,
        s: 0x7F00,
        pc: 0xC000,
        dp: 0x00,
        cc: 0xD4,
        state: State::Syncing,
        cycles: 42,
    }
}

const SAMPLE_TEXT: &str = "MC6809: PC=C000 A=12 B=34 D=1234 X=0400 Y=1000 U=2000 S=7F00 \
     DP=00 CC=D4 (EF.I.Z..)\nstate: syncing, cycles: 42";

fn sample_line() -> DisasmLine {
    DisasmLine {
        addr: 0xC000,
        bytes: vec![0x10, 0x8E, 0x12, 0x34],
        mnemonic: "LDY".into(),
        operand: "#$1234".into(),
    }
}

fn set_registers_action(arguments: Value) -> Action {
    let mut mock = MockBackend::new(vec![Ok(Reply::Registers(sample_registers()))]);
    call_tool(&mut mock, "set_registers", arguments);
    mock.calls.remove(0).action
}

#[test]
fn get_registers_reports_text_and_every_register_with_flags() {
    let mut mock = MockBackend::new(vec![Ok(Reply::Registers(sample_registers()))]);
    let result = call_tool(&mut mock, "get_registers", json!({"vm": "coco"}));
    assert_eq!(text(&result), SAMPLE_TEXT);
    assert_eq!(
        result["structuredContent"],
        json!({
            "cpu": "MC6809", "pc": 0xC000, "a": 0x12, "b": 0x34, "d": 0x1234,
            "x": 0x0400, "y": 0x1000, "u": 0x2000, "s": 0x7F00, "dp": 0, "cc": 0xD4,
            "flags": {
                "e": true, "f": true, "h": false, "i": true,
                "n": false, "z": true, "v": false, "c": false
            },
            "state": "syncing",
            "cycles": 42
        })
    );
    assert_eq!(
        mock.calls[0],
        Request {
            vm: Some("coco".into()),
            action: Action::GetRegisters
        }
    );
}

#[test]
fn get_registers_reports_h_n_v_and_c_each_on_its_own_bit() {
    for (cc, flag, letters) in [
        (mc6809::cc::HALF_CARRY, "h", "..H....."),
        (mc6809::cc::NEGATIVE, "n", "....N..."),
        (mc6809::cc::OVERFLOW, "v", "......V."),
        (mc6809::cc::CARRY, "c", ".......C"),
    ] {
        let regs = CpuRegisters {
            cc,
            ..sample_registers()
        };
        let mut mock = MockBackend::new(vec![Ok(Reply::Registers(regs))]);
        let result = call_tool(&mut mock, "get_registers", json!({}));
        let flags = result["structuredContent"]["flags"].as_object().unwrap();
        for (name, set) in flags {
            assert_eq!(set, &json!(name == flag), "cc={cc:02X} flag {name}");
        }
        assert!(
            text(&result).contains(&format!("CC={cc:02X} ({letters})")),
            "{}",
            text(&result)
        );
    }
}

#[test]
fn set_registers_splits_d_into_a_and_b() {
    assert_eq!(
        set_registers_action(json!({"d": 0xABCD, "pc": 0x4000, "s": 0x7F00})),
        Action::SetRegisters {
            writes: RegisterWrites {
                a: Some(0xAB),
                b: Some(0xCD),
                pc: Some(0x4000),
                s: Some(0x7F00),
                ..RegisterWrites::default()
            }
        }
    );
}

#[test]
fn set_registers_turns_flags_into_set_and_clear_masks_after_cc() {
    assert_eq!(
        set_registers_action(json!({"cc": 0x50, "flags": {"z": true, "c": true, "i": false}})),
        Action::SetRegisters {
            writes: RegisterWrites {
                cc: Some(0x50),
                cc_set: mc6809::cc::ZERO | mc6809::cc::CARRY,
                cc_clear: mc6809::cc::IRQ_MASK,
                ..RegisterWrites::default()
            }
        }
    );
}

#[test]
fn set_registers_maps_e_f_h_n_and_v_to_their_cc_bits() {
    assert_eq!(
        set_registers_action(
            json!({"flags": {"e": true, "f": false, "h": true, "n": false, "v": true}})
        ),
        Action::SetRegisters {
            writes: RegisterWrites {
                cc_set: mc6809::cc::ENTIRE | mc6809::cc::HALF_CARRY | mc6809::cc::OVERFLOW,
                cc_clear: mc6809::cc::FIRQ_MASK | mc6809::cc::NEGATIVE,
                ..RegisterWrites::default()
            }
        }
    );
}

#[test]
fn set_registers_returns_the_registers_after_the_write() {
    let mut mock = MockBackend::new(vec![Ok(Reply::Registers(sample_registers()))]);
    let result = call_tool(&mut mock, "set_registers", json!({"x": 0x0400}));
    assert_eq!(text(&result), SAMPLE_TEXT);
    assert_eq!(result["structuredContent"]["x"], json!(0x0400));
}

#[test]
fn set_registers_rejects_d_with_a_or_b() {
    for arguments in [json!({"d": 1, "a": 2}), json!({"d": 1, "b": 2})] {
        let err = call_err("set_registers", arguments);
        assert_eq!(err.code, INVALID_PARAMS);
        assert_eq!(
            err.message,
            "invalid arguments: give `d` or `a`/`b`, not both"
        );
    }
}

#[test]
fn set_registers_rejects_a_call_that_names_nothing() {
    for arguments in [json!({}), json!({"vm": "coco", "flags": {}})] {
        let err = call_err("set_registers", arguments);
        assert_eq!(err.code, INVALID_PARAMS);
        assert_eq!(
            err.message,
            "invalid arguments: name at least one register or flag"
        );
    }
}

#[test]
fn set_registers_rejects_unknown_registers_flags_and_out_of_range_values() {
    for (arguments, needle) in [
        (json!({"e": 1}), "unknown field `e`"),
        (json!({"flags": {"q": true}}), "unknown field `q`"),
        (json!({"a": 256}), "256"),
        (json!({"pc": 65536}), "65536"),
    ] {
        let err = call_err("set_registers", arguments);
        assert_eq!(err.code, INVALID_PARAMS);
        assert!(err.message.contains(needle), "{}", err.message);
    }
}

#[test]
fn step_defaults_to_one_and_reports_registers_and_next_instruction() {
    let outcome = StepOutcome {
        executed: 1,
        registers: sample_registers(),
        next: sample_line(),
    };
    let mut mock = MockBackend::new(vec![Ok(Reply::Stepped(outcome))]);
    let result = call_tool(&mut mock, "step", json!({}));
    assert_eq!(mock.calls[0].action, Action::Step { count: 1 });
    assert_eq!(
        text(&result),
        format!(
            "Executed 1 instruction(s).\n{SAMPLE_TEXT}\nnext: C000  10 8E 12 34     LDY   #$1234"
        )
    );
    let structured = &result["structuredContent"];
    assert_eq!(structured["executed"], json!(1));
    assert_eq!(structured["registers"]["pc"], json!(0xC000));
    assert_eq!(
        structured["next"],
        json!({"addr": 0xC000, "bytes": [0x10, 0x8E, 0x12, 0x34], "mnemonic": "LDY", "operand": "#$1234"})
    );
}

#[test]
fn step_says_when_a_halted_cpu_ran_fewer_instructions() {
    let outcome = StepOutcome {
        executed: 3,
        registers: sample_registers(),
        next: sample_line(),
    };
    let mut mock = MockBackend::new(vec![Ok(Reply::Stepped(outcome))]);
    let result = call_tool(&mut mock, "step", json!({"count": 5}));
    assert_eq!(mock.calls[0].action, Action::Step { count: 5 });
    assert!(
        text(&result)
            .starts_with("Executed 3 of 5 instruction(s); a cartridge held the CPU halted.\n"),
        "{}",
        text(&result)
    );
}

#[test]
fn step_rejects_counts_outside_its_range() {
    for count in [0, MAX_STEP_COUNT + 1] {
        let err = call_err("step", json!({"count": count}));
        assert_eq!(err.code, INVALID_PARAMS);
        assert_eq!(
            err.message,
            format!("invalid arguments: `count` must be 1..={MAX_STEP_COUNT}")
        );
    }
}

#[test]
fn step_passes_a_refusal_through_as_a_tool_error() {
    let mut mock = MockBackend::new(vec![Err("VM is running".into())]);
    let result = call_tool(&mut mock, "step", json!({}));
    assert_eq!(result["isError"], json!(true));
    assert_eq!(text(&result), "VM is running");
}

#[test]
fn disassemble_defaults_to_the_pc_and_lists_aligned_lines() {
    let nop = DisasmLine {
        addr: 0xC004,
        bytes: vec![0x12],
        mnemonic: "NOP".into(),
        operand: String::new(),
    };
    let mut mock = MockBackend::new(vec![Ok(Reply::Disassembly(vec![sample_line(), nop]))]);
    let result = call_tool(&mut mock, "disassemble", json!({}));
    assert_eq!(
        mock.calls[0].action,
        Action::Disassemble {
            addr: None,
            count: DEFAULT_DISASSEMBLE_COUNT
        }
    );
    assert_eq!(
        text(&result),
        "C000  10 8E 12 34     LDY   #$1234\nC004  12              NOP"
    );
    assert_eq!(
        result["structuredContent"]["lines"][1]["operand"],
        json!("")
    );
    assert_eq!(
        result["structuredContent"]["lines"][1]["bytes"],
        json!([0x12])
    );
}

#[test]
fn disassemble_passes_addr_and_count() {
    let mut mock = MockBackend::new(vec![Ok(Reply::Disassembly(vec![sample_line()]))]);
    call_tool(
        &mut mock,
        "disassemble",
        json!({"addr": 0xA000, "count": 3}),
    );
    assert_eq!(
        mock.calls[0].action,
        Action::Disassemble {
            addr: Some(0xA000),
            count: 3
        }
    );
}

#[test]
fn disassemble_rejects_counts_outside_its_range() {
    for count in [0, MAX_DISASSEMBLE_COUNT + 1] {
        let err = call_err("disassemble", json!({"count": count}));
        assert_eq!(err.code, INVALID_PARAMS);
        assert_eq!(
            err.message,
            format!("invalid arguments: `count` must be 1..={MAX_DISASSEMBLE_COUNT}")
        );
    }
}

#[test]
fn debugger_tools_report_an_unexpected_reply() {
    for (name, arguments) in [
        ("get_registers", json!({})),
        ("set_registers", json!({"a": 1})),
        ("step", json!({})),
        ("disassemble", json!({})),
    ] {
        let mut mock = MockBackend::new(vec![Ok(Reply::Done)]);
        let result = call_tool(&mut mock, name, arguments);
        assert_eq!(result["isError"], json!(true), "{name}");
        assert_eq!(text(&result), UNEXPECTED_REPLY, "{name}");
    }
}

#[test]
fn debugger_tools_route_the_call_to_the_named_vm() {
    let stepped = StepOutcome {
        executed: 1,
        registers: sample_registers(),
        next: sample_line(),
    };
    for (name, arguments, reply) in [
        (
            "set_registers",
            json!({"vm": "coco", "a": 1}),
            Reply::Registers(sample_registers()),
        ),
        ("step", json!({"vm": "coco"}), Reply::Stepped(stepped)),
        (
            "disassemble",
            json!({"vm": "coco"}),
            Reply::Disassembly(vec![sample_line()]),
        ),
    ] {
        let mut mock = MockBackend::new(vec![Ok(reply)]);
        call_tool(&mut mock, name, arguments);
        assert_eq!(mock.calls[0].vm.as_deref(), Some("coco"), "{name}");
    }
}

#[test]
fn get_registers_step_and_disassemble_reject_unknown_arguments() {
    for (name, arguments, needle) in [
        (
            "get_registers",
            json!({"cpu": "MC6809"}),
            "unknown field `cpu`",
        ),
        ("step", json!({"cnt": 1000}), "unknown field `cnt`"),
        (
            "disassemble",
            json!({"address": 0xA000}),
            "unknown field `address`",
        ),
    ] {
        let err = call_err(name, arguments);
        assert_eq!(err.code, INVALID_PARAMS, "{name}");
        assert!(
            err.message.starts_with("invalid arguments: ") && err.message.contains(needle),
            "{name}: {}",
            err.message
        );
    }
}
