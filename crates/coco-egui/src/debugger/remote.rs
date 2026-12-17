//! The MCP debugger tools' view of the panel: the breakpoints, watchpoints
//! and trace ring they edit are the window's own [`Debugger`], so both
//! surfaces always show the same state, and the limits of a
//! `run_until_break` in progress, which [`DebuggerPanel::run_field`] and
//! `CocoApp::run_fields` enforce.

use coco_core::debug::Debugger;

use super::{DebuggerPanel, RUN_BUDGET};
use crate::control::StopCause;

/// Why a second `run_until_break` on the same VM is refused.
pub(crate) const BREAK_RUN_BUSY_ERROR: &str = "a run_until_break is already in progress";

/// The limits of an MCP `run_until_break` in progress.
pub(crate) struct BreakRun {
    /// CPU steps left before the run stops, or `None` for no step limit.
    steps_left: Option<u64>,
    /// Completed fields left before the run stops.
    fields_left: u32,
}

impl DebuggerPanel {
    /// The debugger core the window drives.
    pub(crate) fn core(&self) -> &Debugger {
        &self.core
    }

    /// The debugger core, to edit breakpoints, watchpoints and tracing.
    pub(crate) fn core_mut(&mut self) -> &mut Debugger {
        &mut self.core
    }

    /// Begin a `run_until_break`: stop after `max_fields` completed fields
    /// or `max_steps` CPU steps, whichever comes first, unless a breakpoint
    /// or watchpoint stops it sooner. Forgets the previous stop. Refused
    /// while another one is in progress.
    pub(crate) fn start_break_run(
        &mut self,
        max_fields: u32,
        max_steps: Option<u64>,
    ) -> Result<(), &'static str> {
        if self.break_run.is_some() {
            return Err(BREAK_RUN_BUSY_ERROR);
        }
        self.last_stop = None;
        self.break_run = Some(BreakRun {
            steps_left: max_steps,
            fields_left: max_fields,
        });
        Ok(())
    }

    /// Drop the `run_until_break` limits, if any.
    pub(crate) fn end_break_run(&mut self) {
        self.break_run = None;
    }

    /// Why the last run stopped, once: `None` when nothing stopped it since
    /// the last call or the last [`Self::start_break_run`].
    pub(crate) fn take_stop(&mut self) -> Option<StopCause> {
        self.last_stop.take()
    }

    /// Count one completed field against the `run_until_break` in
    /// progress. Returns `true` when the run ends there, recording
    /// [`StopCause::InstructionLimit`] when the field used up its step
    /// budget, or else [`StopCause::FieldLimit`] when that was its last
    /// field.
    pub(crate) fn note_field(&mut self) -> bool {
        let Some(run) = self.break_run.as_mut() else {
            return false;
        };
        run.fields_left = run.fields_left.saturating_sub(1);
        let cause = if run.steps_left == Some(0) {
            StopCause::InstructionLimit
        } else if run.fields_left == 0 {
            StopCause::FieldLimit
        } else {
            return false;
        };
        self.last_stop = Some(cause);
        true
    }

    /// The step budget of the next `Debugger::run_until_counted` call: the
    /// usual [`RUN_BUDGET`], or less when a `run_until_break` has fewer
    /// steps left, so the run ends exactly on its last step.
    pub(super) fn run_budget(&self) -> u64 {
        match self.break_run.as_ref().and_then(|run| run.steps_left) {
            Some(left) => left.min(RUN_BUDGET),
            None => RUN_BUDGET,
        }
    }

    /// Charge `steps` to the `run_until_break` in progress. Returns `true`
    /// when its step budget is spent.
    pub(super) fn spend_steps(&mut self, steps: u64) -> bool {
        let Some(left) = self
            .break_run
            .as_mut()
            .and_then(|run| run.steps_left.as_mut())
        else {
            return false;
        };
        *left = left.saturating_sub(steps);
        *left == 0
    }

    /// Record why the run stopped; returns `false`, [`Self::run_field`]'s
    /// "pause the VM".
    pub(super) fn stop(&mut self, cause: StopCause) -> bool {
        self.last_stop = Some(cause);
        false
    }
}

#[cfg(test)]
#[path = "remote_test.rs"]
mod tests;
