use serde_json::json;

use crate::control::tool_defs::definitions;
use crate::control::{
    DEFAULT_RUN_FIELDS, DEFAULT_TRACE_COUNT, MAX_RUN_FIELDS, MAX_RUN_INSTRUCTIONS, MAX_TRACE_COUNT,
    MAX_WATCH_LEN,
};

/// The tools this module defines.
const NAMES: [&str; 8] = [
    "set_breakpoint",
    "clear_breakpoint",
    "list_breakpoints",
    "set_watchpoint",
    "clear_watchpoint",
    "run_until_break",
    "set_trace",
    "get_trace",
];

fn definition(name: &str) -> serde_json::Value {
    definitions(true)
        .into_iter()
        .find(|definition| definition["name"] == name)
        .unwrap()
}

#[test]
fn every_tool_rejects_unknown_arguments_in_its_schema() {
    for name in NAMES {
        assert_eq!(
            definition(name)["inputSchema"]["additionalProperties"],
            json!(false),
            "{name}"
        );
    }
}

#[test]
fn only_the_setters_require_arguments() {
    let required = |name| definition(name)["inputSchema"].get("required").cloned();
    assert_eq!(required("set_breakpoint"), Some(json!(["addr"])));
    assert_eq!(required("set_watchpoint"), Some(json!(["addr"])));
    assert_eq!(required("set_trace"), Some(json!(["enabled"])));
    for name in [
        "clear_breakpoint",
        "list_breakpoints",
        "clear_watchpoint",
        "run_until_break",
        "get_trace",
    ] {
        assert_eq!(required(name), None, "{name}");
    }
}

#[test]
fn the_point_tools_share_one_output_schema() {
    let list = definition("list_breakpoints")["outputSchema"].clone();
    for name in [
        "set_breakpoint",
        "clear_breakpoint",
        "set_watchpoint",
        "clear_watchpoint",
    ] {
        assert_eq!(definition(name)["outputSchema"], list, "{name}");
    }
    assert_eq!(list["required"], json!(["breakpoints", "watchpoints"]));
    let range = &list["properties"]["watchpoints"]["items"];
    assert_eq!(
        range["required"],
        json!(["addr", "len", "read", "write", "enabled", "hits"])
    );
    assert_eq!(range["properties"]["len"]["maximum"], json!(0x10000));
}

#[test]
fn watchpoint_schemas_bound_the_range_and_name_every_access() {
    let set = &definition("set_watchpoint")["inputSchema"]["properties"];
    assert_eq!(set["len"]["maximum"], json!(MAX_WATCH_LEN));
    assert_eq!(
        set["access"]["enum"],
        json!(["read", "write", "read_write"])
    );
    assert_eq!(set["access"]["default"], json!("write"));
    let clear = &definition("clear_watchpoint")["inputSchema"]["properties"];
    assert_eq!(clear["len"]["maximum"], json!(MAX_WATCH_LEN));
    assert_eq!(clear["all"]["type"], json!("boolean"));
}

#[test]
fn run_until_break_bounds_its_limits_and_names_every_stop_reason() {
    let def = definition("run_until_break");
    let input = &def["inputSchema"]["properties"];
    assert_eq!(input["max_fields"]["default"], json!(DEFAULT_RUN_FIELDS));
    assert_eq!(input["max_fields"]["maximum"], json!(MAX_RUN_FIELDS));
    assert_eq!(
        input["max_instructions"]["maximum"],
        json!(MAX_RUN_INSTRUCTIONS)
    );
    assert_eq!(input["fast_forward"]["type"], json!("boolean"));
    let output = &def["outputSchema"];
    assert_eq!(
        output["properties"]["reason"]["enum"],
        json!([
            "breakpoint",
            "watchpoint",
            "instruction_limit",
            "field_limit",
            "paused"
        ])
    );
    assert_eq!(output["required"], json!(["reason", "registers", "next"]));
    assert_eq!(
        output["properties"]["registers"],
        definition("get_registers")["outputSchema"]
    );
}

#[test]
fn get_trace_bounds_its_count_to_the_trace_ring() {
    let def = definition("get_trace");
    let count = &def["inputSchema"]["properties"]["count"];
    assert_eq!(count["default"], json!(DEFAULT_TRACE_COUNT));
    assert_eq!(count["maximum"], json!(MAX_TRACE_COUNT));
    assert_eq!(
        usize::from(MAX_TRACE_COUNT),
        coco_core::debug::DEFAULT_TRACE_CAP
    );
    assert_eq!(
        def["outputSchema"]["properties"]["entries"]["maxItems"],
        json!(MAX_TRACE_COUNT)
    );
}
