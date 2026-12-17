use coco_core::debug::WatchKind;
use mc6809::State;
use serde_json::{Value, json};

use super::*;
use crate::control::jsonrpc::INVALID_PARAMS;
use crate::control::protocol::{BreakpointInfo, CpuRegisters, DisasmLine};
use crate::control::tools::{MockBackend, UNEXPECTED_REPLY, call};
use crate::control::{ControlError, Cpu};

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

/// The action `name` sends for `arguments`, answered with `reply`.
fn action_for(name: &str, arguments: Value, reply: Reply) -> Request {
    let mut mock = MockBackend::new(vec![Ok(reply)]);
    let result = call_tool(&mut mock, name, arguments);
    assert_eq!(result["isError"], json!(false), "{result}");
    mock.calls.remove(0)
}

fn points_action(name: &str, arguments: Value) -> Action {
    action_for(name, arguments, Reply::DebugPoints(DebugPoints::default())).action
}

/// The `invalid arguments` message `name` answers `arguments` with, without
/// reaching the backend.
fn invalid_message(name: &str, arguments: Value) -> String {
    let mut mock = MockBackend::new(vec![]);
    let err = call(
        &mut mock,
        json!({"name": name, "arguments": arguments}),
        STRUCTURED,
    )
    .unwrap_err();
    assert!(mock.calls.is_empty(), "{name} must not reach the backend");
    assert_eq!(err.code, INVALID_PARAMS);
    err.message
}

fn text(result: &Value) -> &str {
    result["content"][0]["text"].as_str().unwrap()
}

fn sample_points() -> DebugPoints {
    DebugPoints {
        breakpoints: vec![
            BreakpointInfo {
                addr: 0xC000,
                enabled: true,
                hits: 2,
            },
            BreakpointInfo {
                addr: 0xC010,
                enabled: false,
                hits: 0,
            },
        ],
        watchpoints: vec![
            WatchRange {
                addr: 0x0400,
                len: 0x200,
                read: false,
                write: true,
                enabled: true,
                hits: 3,
            },
            WatchRange {
                addr: 0xFF00,
                len: 1,
                read: true,
                write: true,
                enabled: false,
                hits: 0,
            },
        ],
    }
}

#[test]
fn list_breakpoints_renders_text_and_structured_content() {
    let mut mock = MockBackend::new(vec![Ok(Reply::DebugPoints(sample_points()))]);
    let result = call_tool(&mut mock, "list_breakpoints", json!({"vm": "coco"}));
    assert_eq!(
        text(&result),
        "breakpoints:\n  $C000 enabled, hits 2\n  $C010 disabled, hits 0\nwatchpoints:\n  \
         $0400-$05FF write, enabled, hits 3\n  $FF00 read/write, disabled, hits 0"
    );
    assert_eq!(
        result["structuredContent"],
        json!({
            "breakpoints": [
                {"addr": 0xC000, "enabled": true, "hits": 2},
                {"addr": 0xC010, "enabled": false, "hits": 0}
            ],
            "watchpoints": [
                {"addr": 0x0400, "len": 0x200, "read": false, "write": true, "enabled": true, "hits": 3},
                {"addr": 0xFF00, "len": 1, "read": true, "write": true, "enabled": false, "hits": 0}
            ]
        })
    );
    assert_eq!(
        mock.calls[0],
        Request {
            vm: Some("coco".into()),
            action: Action::ListBreakpoints
        }
    );
}

#[test]
fn an_empty_list_says_none_and_read_only_access_reads_as_read() {
    let points = DebugPoints {
        breakpoints: vec![],
        watchpoints: vec![WatchRange {
            addr: 0x0400,
            len: 1,
            read: true,
            write: false,
            enabled: true,
            hits: 0,
        }],
    };
    let mut mock = MockBackend::new(vec![Ok(Reply::DebugPoints(points))]);
    let result = call_tool(&mut mock, "set_watchpoint", json!({"addr": 0x0400}));
    assert_eq!(
        text(&result),
        "breakpoints: none\nwatchpoints:\n  $0400 read, enabled, hits 0"
    );

    let mut mock = MockBackend::new(vec![Ok(Reply::DebugPoints(DebugPoints::default()))]);
    let result = call_tool(&mut mock, "list_breakpoints", json!({}));
    assert_eq!(text(&result), "breakpoints: none\nwatchpoints: none");
}

#[test]
fn a_watch_range_with_no_access_says_so() {
    let range = WatchRange {
        addr: 0x0400,
        len: 1,
        read: false,
        write: false,
        enabled: true,
        hits: 0,
    };
    assert_eq!(watch_line(&range), "  $0400 no access, enabled, hits 0");
}

#[test]
fn a_points_tool_given_another_reply_reports_it() {
    let mut mock = MockBackend::new(vec![Ok(Reply::Done)]);
    let result = call_tool(&mut mock, "list_breakpoints", json!({}));
    assert_eq!(result["isError"], json!(true));
    assert_eq!(text(&result), UNEXPECTED_REPLY);
}

#[test]
fn set_breakpoint_enables_by_default() {
    assert_eq!(
        points_action("set_breakpoint", json!({"addr": 0xC000})),
        Action::SetBreakpoint {
            addr: 0xC000,
            enabled: true
        }
    );
    assert_eq!(
        points_action("set_breakpoint", json!({"addr": 0xC000, "enabled": false})),
        Action::SetBreakpoint {
            addr: 0xC000,
            enabled: false
        }
    );
}

#[test]
fn set_breakpoint_rejects_unknown_arguments() {
    let message = invalid_message("set_breakpoint", json!({"addr": 1, "when": "a == 0"}));
    assert!(
        message.starts_with("invalid arguments: unknown field `when`"),
        "{message}"
    );
}

#[test]
fn clear_breakpoint_takes_an_address_or_all() {
    assert_eq!(
        points_action("clear_breakpoint", json!({"addr": 0xC000})),
        Action::ClearBreakpoint { addr: Some(0xC000) }
    );
    assert_eq!(
        points_action("clear_breakpoint", json!({"all": true})),
        Action::ClearBreakpoint { addr: None }
    );
}

#[test]
fn clear_breakpoint_needs_exactly_one_of_address_and_all() {
    for arguments in [
        json!({}),
        json!({"all": false}),
        json!({"addr": 0xC000, "all": true}),
    ] {
        assert_eq!(
            invalid_message("clear_breakpoint", arguments),
            "invalid arguments: give `addr`, or `all: true`"
        );
    }
}

#[test]
fn set_watchpoint_watches_one_address_for_writes_by_default() {
    assert_eq!(
        points_action("set_watchpoint", json!({"addr": 0x0400})),
        Action::SetWatchpoint {
            span: AddrSpan {
                addr: 0x0400,
                len: 1
            },
            access: WatchAccess::Write
        }
    );
}

#[test]
fn set_watchpoint_takes_every_access_and_a_range_ending_at_ffff() {
    for (name, access) in [
        ("read", WatchAccess::Read),
        ("write", WatchAccess::Write),
        ("read_write", WatchAccess::ReadWrite),
    ] {
        let arguments = json!({"addr": 0xFFF0, "len": 16, "access": name});
        assert_eq!(
            points_action("set_watchpoint", arguments),
            Action::SetWatchpoint {
                span: AddrSpan {
                    addr: 0xFFF0,
                    len: 16
                },
                access
            }
        );
    }
}

#[test]
fn set_watchpoint_takes_the_longest_range() {
    assert_eq!(
        points_action("set_watchpoint", json!({"addr": 0, "len": MAX_WATCH_LEN})),
        Action::SetWatchpoint {
            span: AddrSpan {
                addr: 0,
                len: MAX_WATCH_LEN
            },
            access: WatchAccess::Write
        }
    );
}

#[test]
fn set_watchpoint_rejects_a_bad_length_range_or_access() {
    for len in [0, MAX_WATCH_LEN + 1] {
        assert_eq!(
            invalid_message("set_watchpoint", json!({"addr": 0, "len": len})),
            format!("invalid arguments: `len` must be 1..={MAX_WATCH_LEN}")
        );
    }
    assert_eq!(
        invalid_message("set_watchpoint", json!({"addr": 0xFFF0, "len": 17})),
        "invalid arguments: the range must end by $FFFF"
    );
    let message = invalid_message("set_watchpoint", json!({"addr": 0, "access": "execute"}));
    assert!(
        message.starts_with("invalid arguments: unknown variant `execute`"),
        "{message}"
    );
}

#[test]
fn clear_watchpoint_takes_a_range_or_all() {
    assert_eq!(
        points_action("clear_watchpoint", json!({"addr": 0x0400, "len": 4})),
        Action::ClearWatchpoint {
            span: Some(AddrSpan {
                addr: 0x0400,
                len: 4
            })
        }
    );
    assert_eq!(
        points_action("clear_watchpoint", json!({"addr": 0x0400})),
        Action::ClearWatchpoint {
            span: Some(AddrSpan {
                addr: 0x0400,
                len: 1
            })
        }
    );
    assert_eq!(
        points_action("clear_watchpoint", json!({"all": true})),
        Action::ClearWatchpoint { span: None }
    );
}

#[test]
fn clear_watchpoint_rejects_a_mix_of_range_and_all() {
    for arguments in [
        json!({}),
        json!({"len": 4}),
        json!({"all": true, "len": 4}),
        json!({"all": true, "addr": 0}),
    ] {
        assert_eq!(
            invalid_message("clear_watchpoint", arguments),
            "invalid arguments: give `addr` (and optionally `len`), or `all: true`"
        );
    }
    for len in [0, MAX_WATCH_LEN + 1] {
        assert_eq!(
            invalid_message("clear_watchpoint", json!({"addr": 0, "len": len})),
            format!("invalid arguments: `len` must be 1..={MAX_WATCH_LEN}")
        );
    }
    assert_eq!(
        invalid_message("clear_watchpoint", json!({"addr": 0xFFFF, "len": 2})),
        "invalid arguments: the range must end by $FFFF"
    );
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
        state: State::Running,
        cycles: 42,
    }
}

const SAMPLE_REGISTERS_TEXT: &str = "MC6809: PC=C000 A=12 B=34 D=1234 X=0400 Y=1000 U=2000 \
     S=7F00 DP=00 CC=D4 (EF.I.Z..)\nstate: running, cycles: 42";

fn break_reply(reason: StopCause) -> Reply {
    Reply::Break(BreakOutcome {
        reason,
        registers: sample_registers(),
        next: DisasmLine {
            addr: 0xC000,
            bytes: vec![0x12],
            mnemonic: "NOP".into(),
            operand: String::new(),
        },
    })
}

fn run_result(reason: StopCause) -> Value {
    let mut mock = MockBackend::new(vec![Ok(break_reply(reason))]);
    call_tool(&mut mock, "run_until_break", json!({}))
}

#[test]
fn run_until_break_runs_its_default_fields_with_no_step_limit() {
    let request = action_for(
        "run_until_break",
        json!({}),
        break_reply(StopCause::FieldLimit),
    );
    assert_eq!(
        request.action,
        Action::RunUntilBreak {
            max_fields: DEFAULT_RUN_FIELDS,
            max_instructions: None,
            fast_forward: false
        }
    );
}

#[test]
fn run_until_break_passes_its_limits_and_fast_forward() {
    let arguments = json!({
        "vm": "coco", "max_fields": MAX_RUN_FIELDS,
        "max_instructions": MAX_RUN_INSTRUCTIONS, "fast_forward": true
    });
    let request = action_for(
        "run_until_break",
        arguments,
        break_reply(StopCause::FieldLimit),
    );
    assert_eq!(
        request,
        Request {
            vm: Some("coco".into()),
            action: Action::RunUntilBreak {
                max_fields: MAX_RUN_FIELDS,
                max_instructions: Some(MAX_RUN_INSTRUCTIONS),
                fast_forward: true
            }
        }
    );
}

#[test]
fn run_until_break_rejects_limits_outside_their_ranges() {
    for fields in [0, MAX_RUN_FIELDS + 1] {
        assert_eq!(
            invalid_message("run_until_break", json!({"max_fields": fields})),
            format!("invalid arguments: `max_fields` must be 1..={MAX_RUN_FIELDS}")
        );
    }
    for steps in [0, MAX_RUN_INSTRUCTIONS + 1] {
        assert_eq!(
            invalid_message("run_until_break", json!({"max_instructions": steps})),
            format!("invalid arguments: `max_instructions` must be 1..={MAX_RUN_INSTRUCTIONS}")
        );
    }
}

#[test]
fn a_breakpoint_stop_names_its_address() {
    let result = run_result(StopCause::Breakpoint(0xC000));
    assert_eq!(
        text(&result),
        format!(
            "Stopped at the breakpoint at $C000.\n{SAMPLE_REGISTERS_TEXT}\nnext: C000  12              NOP"
        )
    );
    let structured = &result["structuredContent"];
    assert_eq!(structured["reason"], json!("breakpoint"));
    assert_eq!(structured["addr"], json!(0xC000));
    assert!(structured.get("access").is_none());
    assert_eq!(structured["registers"]["pc"], json!(0xC000));
    assert_eq!(structured["next"]["mnemonic"], json!("NOP"));
}

#[test]
fn a_watchpoint_stop_names_its_address_and_access() {
    for (kind, word) in [(WatchKind::Read, "read"), (WatchKind::Write, "write")] {
        let result = run_result(StopCause::Watchpoint { addr: 0x0400, kind });
        assert!(
            text(&result).starts_with(&format!(
                "Stopped by a {word} of the watched address $0400.\n"
            )),
            "{result}"
        );
        let structured = &result["structuredContent"];
        assert_eq!(structured["reason"], json!("watchpoint"));
        assert_eq!(structured["addr"], json!(0x0400));
        assert_eq!(structured["access"], json!(word));
    }
}

#[test]
fn a_limit_or_pause_stop_has_no_address() {
    for (reason, id, summary) in [
        (
            StopCause::InstructionLimit,
            "instruction_limit",
            "Stopped: `max_instructions` ran out.",
        ),
        (
            StopCause::FieldLimit,
            "field_limit",
            "Stopped: `max_fields` ran out.",
        ),
        (
            StopCause::Paused,
            "paused",
            "Stopped: the VM was paused or suspended elsewhere.",
        ),
    ] {
        let result = run_result(reason);
        assert!(
            text(&result).starts_with(&format!("{summary}\n")),
            "{result}"
        );
        let structured = &result["structuredContent"];
        assert_eq!(structured["reason"], json!(id));
        assert!(structured.get("addr").is_none());
        assert!(structured.get("access").is_none());
    }
}

#[test]
fn run_until_break_reports_a_backend_error() {
    let mut mock = MockBackend::new(vec![Err(ControlError::from(
        "a run_until_break is already in progress",
    ))]);
    let result = call_tool(&mut mock, "run_until_break", json!({}));
    assert_eq!(result["isError"], json!(true));
    assert_eq!(text(&result), "a run_until_break is already in progress");
}

#[test]
fn set_trace_reports_the_new_state() {
    for (arguments, expected_text, enabled, clear) in [
        (json!({"enabled": true}), "Tracing on.", true, false),
        (
            json!({"enabled": false, "clear": true}),
            "Tracing off; trace cleared.",
            false,
            true,
        ),
    ] {
        let mut mock = MockBackend::new(vec![Ok(Reply::Done)]);
        let result = call_tool(&mut mock, "set_trace", arguments);
        assert_eq!(text(&result), expected_text);
        assert_eq!(mock.calls[0].action, Action::SetTrace { enabled, clear });
    }
}

#[test]
fn set_trace_needs_enabled() {
    assert_eq!(
        invalid_message("set_trace", json!({"clear": true})),
        "invalid arguments: missing field `enabled`"
    );
}

fn trace_entry(pc: u16) -> TraceEntry {
    TraceEntry {
        pc,
        a: 0x12,
        b: 0x34,
        x: 0x5678,
        y: 0x9ABC,
        u: 0xDEF0,
        s: 0x1357,
        dp: 0x24,
        cc: 0x68,
    }
}

#[test]
fn get_trace_asks_for_its_default_count() {
    let reply = Reply::Trace(TraceDump {
        enabled: true,
        entries: vec![],
    });
    let request = action_for("get_trace", json!({}), reply);
    assert_eq!(
        request.action,
        Action::GetTrace {
            count: DEFAULT_TRACE_COUNT
        }
    );
}

#[test]
fn get_trace_rejects_counts_outside_its_range() {
    for count in [0, MAX_TRACE_COUNT + 1] {
        assert_eq!(
            invalid_message("get_trace", json!({"count": count})),
            format!("invalid arguments: `count` must be 1..={MAX_TRACE_COUNT}")
        );
    }
}

#[test]
fn get_trace_lists_one_line_per_entry() {
    let dump = TraceDump {
        enabled: false,
        entries: vec![trace_entry(0x8C1B), trace_entry(0x8C1D)],
    };
    let mut mock = MockBackend::new(vec![Ok(Reply::Trace(dump))]);
    let result = call_tool(&mut mock, "get_trace", json!({"count": 2}));
    assert_eq!(
        text(&result),
        "8C1B:  A=12 B=34 X=5678 Y=9ABC U=DEF0 S=1357 DP=24 CC=68\n\
         8C1D:  A=12 B=34 X=5678 Y=9ABC U=DEF0 S=1357 DP=24 CC=68"
    );
    let entry = json!({
        "a": 0x12, "b": 0x34, "x": 0x5678, "y": 0x9ABC, "u": 0xDEF0,
        "s": 0x1357, "dp": 0x24, "cc": 0x68
    });
    let mut first = entry.clone();
    first["pc"] = json!(0x8C1B);
    let mut second = entry;
    second["pc"] = json!(0x8C1D);
    assert_eq!(
        result["structuredContent"],
        json!({"enabled": false, "entries": [first, second]})
    );
}

#[test]
fn an_empty_trace_says_whether_tracing_is_on() {
    for (enabled, expected) in [
        (
            true,
            "The trace is empty: no instruction has run since tracing was turned on or cleared.",
        ),
        (
            false,
            "The trace is empty: tracing is off; turn it on with set_trace.",
        ),
    ] {
        let dump = TraceDump {
            enabled,
            entries: vec![],
        };
        let mut mock = MockBackend::new(vec![Ok(Reply::Trace(dump))]);
        let result = call_tool(&mut mock, "get_trace", json!({}));
        assert_eq!(text(&result), expected);
        assert_eq!(
            result["structuredContent"],
            json!({"enabled": enabled, "entries": []})
        );
    }
}
