use serde_json::json;

use crate::control::tool_defs::definitions;
use crate::control::{DEFAULT_DISASSEMBLE_COUNT, MAX_DISASSEMBLE_COUNT, MAX_STEP_COUNT};

fn definition(name: &str) -> serde_json::Value {
    definitions(true)
        .into_iter()
        .find(|definition| definition["name"] == name)
        .unwrap()
}

#[test]
fn register_tools_share_one_output_schema_naming_every_flag_and_state() {
    let get = definition("get_registers")["outputSchema"].clone();
    assert_eq!(definition("set_registers")["outputSchema"], get);
    assert_eq!(
        definition("step")["outputSchema"]["properties"]["registers"],
        get
    );
    assert_eq!(
        get["properties"]["flags"]["required"],
        json!(["e", "f", "h", "i", "n", "z", "v", "c"])
    );
    assert_eq!(
        get["properties"]["state"]["enum"],
        json!(["running", "syncing", "waiting"])
    );
}

#[test]
fn set_registers_rejects_unknown_registers_and_flags_in_its_schema() {
    let schema = &definition("set_registers")["inputSchema"];
    assert_eq!(schema["additionalProperties"], json!(false));
    assert_eq!(
        schema["properties"]["flags"]["additionalProperties"],
        json!(false)
    );
    assert!(schema.get("required").is_none());
    assert_eq!(schema["properties"]["pc"]["maximum"], json!(u16::MAX));
    assert_eq!(schema["properties"]["a"]["maximum"], json!(u8::MAX));
}

#[test]
fn write_tools_say_they_are_refused_while_running() {
    for name in ["set_registers", "step"] {
        let description = definition(name)["description"].as_str().unwrap().to_owned();
        assert!(
            description.contains("Refused while the VM is running"),
            "{name}: {description}"
        );
    }
}

#[test]
fn step_and_disassemble_bound_their_counts() {
    let step = &definition("step")["inputSchema"]["properties"]["count"];
    assert_eq!(step["minimum"], json!(1));
    assert_eq!(step["maximum"], json!(MAX_STEP_COUNT));
    assert_eq!(step["default"], json!(1));
    let disassemble = &definition("disassemble")["inputSchema"]["properties"]["count"];
    assert_eq!(disassemble["minimum"], json!(1));
    assert_eq!(disassemble["maximum"], json!(MAX_DISASSEMBLE_COUNT));
    assert_eq!(disassemble["default"], json!(DEFAULT_DISASSEMBLE_COUNT));
}

#[test]
fn every_debugger_tool_input_schema_rejects_unknown_properties() {
    for name in ["get_registers", "set_registers", "step", "disassemble"] {
        assert_eq!(
            definition(name)["inputSchema"]["additionalProperties"],
            json!(false),
            "{name}"
        );
    }
}
