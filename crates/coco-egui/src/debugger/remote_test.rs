use super::*;
use crate::control::StopCause;

/// A step budget below [`RUN_BUDGET`], so it caps one run.
const FEW_STEPS: u64 = 5;

#[test]
fn without_a_break_run_the_budget_is_the_usual_one_and_nothing_stops() {
    let mut panel = DebuggerPanel::new();
    assert_eq!(panel.run_budget(), RUN_BUDGET);
    assert!(!panel.spend_steps(u64::MAX));
    assert!(!panel.note_field());
    assert_eq!(panel.take_stop(), None);
}

#[test]
fn a_step_limit_caps_the_run_budget_and_stops_once_spent() {
    let mut panel = DebuggerPanel::new();
    panel.start_break_run(10, Some(FEW_STEPS)).unwrap();
    assert_eq!(panel.run_budget(), FEW_STEPS);

    assert!(!panel.spend_steps(2));
    assert_eq!(panel.run_budget(), FEW_STEPS - 2);
    assert!(panel.spend_steps(FEW_STEPS - 2));
}

#[test]
fn a_step_limit_above_the_run_budget_keeps_the_run_budget() {
    let mut panel = DebuggerPanel::new();
    panel.start_break_run(10, Some(RUN_BUDGET + 1)).unwrap();
    assert_eq!(panel.run_budget(), RUN_BUDGET);
}

#[test]
fn without_a_step_limit_only_fields_stop_the_run() {
    let mut panel = DebuggerPanel::new();
    panel.start_break_run(2, None).unwrap();
    assert_eq!(panel.run_budget(), RUN_BUDGET);
    assert!(!panel.spend_steps(u64::MAX));

    assert!(!panel.note_field());
    assert_eq!(panel.take_stop(), None);
    assert!(panel.note_field());
    assert_eq!(panel.take_stop(), Some(StopCause::FieldLimit));
    assert_eq!(panel.take_stop(), None, "a stop is taken once");
}

#[test]
fn a_second_break_run_is_refused_until_the_first_ends() {
    let mut panel = DebuggerPanel::new();
    panel.start_break_run(1, None).unwrap();
    assert_eq!(panel.start_break_run(1, None), Err(BREAK_RUN_BUSY_ERROR));

    panel.end_break_run();
    assert!(!panel.note_field(), "an ended run counts no fields");
    assert_eq!(panel.start_break_run(1, None), Ok(()));
}

#[test]
fn starting_a_break_run_forgets_the_previous_stop() {
    let mut panel = DebuggerPanel::new();
    panel.stop(StopCause::Breakpoint(0xC000));
    panel.start_break_run(1, None).unwrap();
    assert_eq!(panel.take_stop(), None);
}

#[test]
fn a_field_that_spends_the_step_budget_ends_the_run_on_the_instruction_limit() {
    let mut panel = DebuggerPanel::new();
    panel.start_break_run(1, Some(FEW_STEPS)).unwrap();
    assert!(panel.spend_steps(FEW_STEPS));
    assert!(panel.note_field());
    assert_eq!(panel.take_stop(), Some(StopCause::InstructionLimit));
}

#[test]
fn a_spent_step_budget_ends_the_run_with_fields_still_left() {
    let mut panel = DebuggerPanel::new();
    panel.start_break_run(3, Some(FEW_STEPS)).unwrap();
    assert!(panel.spend_steps(FEW_STEPS));
    assert!(panel.note_field());
    assert_eq!(panel.take_stop(), Some(StopCause::InstructionLimit));
}
