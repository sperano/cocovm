//! The built-in MCP server's request queue (`crate::control`): binding,
//! draining queued requests into per-VM actions (`control::dispatch`), and
//! resolving deferred ("pending") requests once the VM has finished the work
//! (`control::pending`).
//!
//! A request names its target VM by manager slug, or omits it to mean "the
//! only running VM" (`crate::control::protocol`'s own doc comment) —
//! [`ManagerApp::resolve_vm`] is the one place that convention is applied.

use std::time::{Duration, Instant};

use eframe::egui;

use super::{MachineEntry, ManagerApp};

mod dispatch;
mod lifecycle;
mod media;
mod pending;
mod state;
mod vm_info;

/// Slack a deferred request (`type_text`, `press_keys`, `wait`) gets beyond
/// the wall-clock time its fields should take, before it times out.
const CONTROL_DEFER_MARGIN: Duration = Duration::from_secs(10);
/// Most deferred control operations retained across all VMs.
pub(super) const MAX_PENDING_CONTROL_REQUESTS: usize = 16;
/// Most queued control requests applied during one manager update.
pub(super) const MAX_CONTROL_DISPATCH_PER_UPDATE: usize = 8;

const CONTROL_PENDING_OVERLOADED: &str = "too many deferred control requests; retry later";

/// A request whose reply is deferred until the VM finishes some work.
/// Targets the VM by slug, not entry index — an index can shift under a
/// pending request (a rename, another entry inserted/removed), a slug can't.
pub(super) struct PendingControl {
    reply: crate::control::ReplyHandle,
    slug: String,
    condition: PendingCondition,
    deadline: Instant,
    /// Taps still queued when a `type_text` burst was last checked.
    remaining_taps: usize,
    /// Whether this request started an unthrottled run on its target
    /// (`CocoApp::start_fast_forward`). The run is cancelled the moment the
    /// request leaves [`ManagerApp::pending`] for any reason, so a timed-out
    /// or abandoned `wait` never leaves a VM racing with nobody waiting.
    fast_forward: bool,
}

impl PendingControl {
    /// Mark this request as the owner of its target's fast-forward.
    fn with_fast_forward(mut self) -> Self {
        self.fast_forward = true;
        self
    }

    /// A `type_text` burst drained to `remaining` taps. A busy target stretches
    /// taps, so keep the deadline at least [`CONTROL_DEFER_MARGIN`] past this.
    fn note_progress(&mut self, remaining: usize, now: Instant) {
        self.remaining_taps = remaining;
        self.deadline = self.deadline.max(now + CONTROL_DEFER_MARGIN);
    }

    pub(super) fn retarget(&mut self, old_slug: &str, new_slug: &str) {
        if self.slug == old_slug {
            self.slug = new_slug.to_string();
        }
    }

    fn is_abandoned(&self) -> bool {
        self.reply.is_abandoned()
    }

    /// `expected_fields` at `field_rate_hz` sets the deadline, plus
    /// [`CONTROL_DEFER_MARGIN`].
    fn new(
        reply: crate::control::ReplyHandle,
        slug: String,
        condition: PendingCondition,
        expected_fields: u64,
        field_rate_hz: f64,
    ) -> Self {
        let expected = Duration::from_secs_f64(expected_fields as f64 / field_rate_hz);
        Self {
            reply,
            slug,
            condition,
            deadline: Instant::now() + expected + CONTROL_DEFER_MARGIN,
            remaining_taps: usize::MAX,
            fast_forward: false,
        }
    }
}

/// What a [`PendingControl`] is waiting for, checked against its target
/// entry's live `CocoApp` each frame (`control::pending::check_pending`).
enum PendingCondition {
    /// `type_text`: `CocoApp::remote_type_ahead` has drained.
    TypeTextDrained,
    /// `press_keys`: `CocoApp::remote_held` has released and cleared.
    KeysReleased,
    /// `wait`: `CocoApp::fields_run` has reached the target count.
    WaitUntilField(u64),
    /// `wait_for_text`: match before the terminal field, then time out with
    /// the last snapshot.
    WaitForText {
        matcher: crate::control::TextMatcher,
        terminal_field: u64,
    },
    /// `run_until_break`: the VM has stopped, by the debugger or otherwise.
    DebuggerStop,
}

impl PendingCondition {
    /// Named for the timeout error message.
    fn describe(&self) -> &'static str {
        match self {
            PendingCondition::TypeTextDrained => "typed text to drain",
            PendingCondition::KeysReleased => "held keys to release",
            PendingCondition::WaitUntilField(_) => "the requested fields to elapse",
            PendingCondition::WaitForText { .. } => "screen text",
            PendingCondition::DebuggerStop => "a debugger stop",
        }
    }
}

/// The wire protocol's status for `entry`, distinct from
/// [`super::vm_status_label`]'s human-readable UI labels.
fn control_status(entry: &MachineEntry) -> crate::control::VmStatus {
    if entry.suspended {
        crate::control::VmStatus::Suspended
    } else if entry.vm.is_some() {
        crate::control::VmStatus::Running
    } else {
        crate::control::VmStatus::PoweredOff
    }
}

/// Bind the control listener on `port` at startup, waking `ctx` whenever a
/// request lands. `port == 0` disables the listener outright; a bind failure
/// is logged and also disables it — neither is fatal to the app.
pub(super) fn bind_control(
    port: u16,
    access: &crate::control::ControlAccess,
    ctx: &egui::Context,
) -> Option<crate::control::ControlServer> {
    try_bind_control(port, access, ctx).unwrap_or_else(|e| {
        tracing::warn!("{e}");
        None
    })
}

/// [`bind_control`]'s fallible core: `Ok(None)` for `port == 0`, `Err` naming
/// the address a bind failed on. Warns when `access` asks for every
/// interface without a token, which keeps the listener on loopback.
fn try_bind_control(
    port: u16,
    access: &crate::control::ControlAccess,
    ctx: &egui::Context,
) -> Result<Option<crate::control::ControlServer>, String> {
    if port == 0 {
        return Ok(None);
    }
    if access.bind_all_refused() {
        tracing::warn!(
            "control: control_bind_all needs a control_token; listening on loopback only"
        );
    }
    let ctx = ctx.clone();
    let wake: crate::control::Wake = std::sync::Arc::new(move || ctx.request_repaint());
    let ip = access.listen_ip();
    let server = crate::control::ControlServer::bind_with(port, access, wake)
        .map_err(|e| format!("control: could not bind {ip}:{port}: {e}"))?;
    let auth = if access.token.is_some() {
        "bearer token required"
    } else {
        "no token required"
    };
    tracing::info!("control: listening on {} ({auth})", server.local_addr());
    Ok(Some(server))
}

impl ManagerApp {
    /// The live listener's port, `0` when there is none.
    pub(super) fn control_port(&self) -> u16 {
        self.control
            .as_ref()
            .map_or(0, crate::control::ControlServer::port)
    }

    /// Move the listener to `port` for a Settings save: a no-op when already
    /// there. Binds the new port before the assignment drops the old
    /// listener, so an `Err` keeps the old one serving (its open connections
    /// finish on their own either way).
    pub(super) fn rebind_control(&mut self, port: u16, ctx: &egui::Context) -> Result<(), String> {
        if port == self.control_port() {
            return Ok(());
        }
        self.control = try_bind_control(port, &self.control_access, ctx)?;
        Ok(())
    }

    /// Dispatch up to [`MAX_CONTROL_DISPATCH_PER_UPDATE`] queued requests.
    /// Immediate actions reply right away; others join [`Self::pending`].
    /// Called once per `update()`, before [`Self::draw_running_vms`].
    pub(super) fn drain_control(&mut self) {
        let Some(server) = self.control.as_ref() else {
            return;
        };
        server.begin_dispatch();
        let mut dispatched = 0;
        while dispatched < MAX_CONTROL_DISPATCH_PER_UPDATE {
            let Some(incoming) = self.control.as_ref().and_then(|server| server.try_recv()) else {
                break;
            };
            self.dispatch_control(incoming);
            dispatched += 1;
        }
        if dispatched == MAX_CONTROL_DISPATCH_PER_UPDATE {
            self.control
                .as_ref()
                .expect("control server remained bound during dispatch")
                .request_dispatch();
        }
    }

    /// Drop every pending request whose connection stopped waiting,
    /// cancelling the fast-forward any of them owned. Runs before a new
    /// request is deferred and at the start of each resolution pass.
    fn prune_abandoned_pending(&mut self) {
        let (abandoned, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pending)
            .into_iter()
            .partition(PendingControl::is_abandoned);
        self.pending = kept;
        for pending in &abandoned {
            self.release_pending(pending);
        }
    }

    /// Undo what a request leaving [`Self::pending`] still holds on its
    /// target: the fast-forward it started, if any, and a `run_until_break`'s
    /// limits, so a VM it leaves running never stops for a call nobody
    /// waits on. The target is looked up by slug and may already be gone.
    fn release_pending(&mut self, pending: &PendingControl) {
        let break_run = matches!(pending.condition, PendingCondition::DebuggerStop);
        if !pending.fast_forward && !break_run {
            return;
        }
        if let Some(idx) = self.entry_index(&pending.slug)
            && let Some(vm) = self.entries[idx].vm.as_mut()
        {
            if pending.fast_forward {
                vm.stop_fast_forward();
            }
            if break_run {
                vm.debugger.end_break_run();
            }
        }
    }

    /// Every machine the manager knows, with its wire-protocol status,
    /// hardware, cartridge, and media.
    fn vm_infos(&self) -> Vec<crate::control::VmInfo> {
        self.entries.iter().map(vm_info::vm_info).collect()
    }

    /// Resolve a request's `vm` slug to an entry index. `None` selects the
    /// sole Running entry (`crate::control::protocol`'s convention), erroring
    /// out by name when there are zero or several. `require_running`
    /// additionally rejects a *named* entry that isn't Running — every
    /// mutating action but the lifecycle ones sets this (`start_vm`,
    /// `stop_vm`, and `suspend_vm` must resolve a Suspended or Powered Off
    /// target to bring it up, power it off, or report it as a no-op).
    fn resolve_vm(&self, vm: &Option<String>, require_running: bool) -> Result<usize, String> {
        match vm {
            Some(slug) => {
                let idx = self
                    .entry_index(slug)
                    .ok_or_else(|| format!("no VM named '{slug}'"))?;
                if require_running && !self.entries[idx].is_running() {
                    return Err(format!("VM '{slug}' is not running; call start_vm first"));
                }
                Ok(idx)
            }
            None => self.resolve_sole_running_vm(),
        }
    }

    /// [`Self::resolve_vm`]'s no-slug case: the one Running entry, or a
    /// message naming every candidate when there are zero or several.
    fn resolve_sole_running_vm(&self) -> Result<usize, String> {
        let running: Vec<usize> = (0..self.entries.len())
            .filter(|&i| self.entries[i].is_running())
            .collect();
        match running.as_slice() {
            [idx] => Ok(*idx),
            [] => Err("no VM is running; specify vm".to_string()),
            _ => {
                let slugs: Vec<&str> = running
                    .iter()
                    .map(|&i| self.entries[i].slug.as_str())
                    .collect();
                Err(format!(
                    "multiple VMs are running ({}); specify vm",
                    slugs.join(", ")
                ))
            }
        }
    }

    /// [`Self::resolve_vm`] for a read-only action: a *named* entry must
    /// merely be alive, not necessarily Running — a suspended-but-open
    /// window's frozen state can be inspected. The no-slug case still
    /// requires the sole Running entry.
    fn resolve_alive(&self, vm: &Option<String>) -> Result<usize, String> {
        let idx = self.resolve_vm(vm, false)?;
        if self.entries[idx].vm.is_none() {
            return Err(format!(
                "VM '{}' is not running; call start_vm first",
                self.entries[idx].slug
            ));
        }
        Ok(idx)
    }
}

#[cfg(test)]
#[path = "control_test.rs"]
mod tests;
