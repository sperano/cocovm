use crate::*;

pub(crate) mod quick_states;

/// Hover text for the Start tile, only enabled while suspended.
const RESUME_HOVER: &str = "Resume this machine";
/// Disabled-hover text for the Start tile while the machine runs.
const START_DISABLED_HOVER: &str = "This machine is already running";
/// Disabled-hover text for the Suspend tile while suspended.
const SUSPEND_DISABLED_HOVER: &str = "This machine is already suspended";
/// Hover text for the Stop tile while running.
const STOP_HOVER: &str = "Choose whether to suspend or shut down this machine";
/// Hover text for the Stop tile while suspended: closing only drops the
/// window, the frozen state stays (the manager's Stop is what discards it).
const STOP_SUSPENDED_HOVER: &str = "Close this window — the machine stays suspended";
/// Hover text for the Reset tile.
const RESET_HOVER: &str = "Press the reset button";
/// Disabled-hover text for the Reset tile while suspended — resetting the
/// live object would desync it from the frozen `.ccstate`.
const RESET_DISABLED_HOVER: &str = "Resume the machine before resetting it";

/// Debug tile glyph — U+1F41E lady beetle, verified present in egui's
/// bundled NotoEmoji-Regular (monochrome, so it tints with the widget text
/// color like the manager toolbar's own emoji icons).
#[cfg(feature = "debug-ui")]
const DEBUG_GLYPH: &str = "🐞";
/// Caption under [`DEBUG_GLYPH`].
#[cfg(feature = "debug-ui")]
const DEBUG_LABEL: &str = "Debug";
/// Hover text for the Debug tile; [`CocoApp::toolbar_ui`] appends the
/// platform-formatted Debugger hotkey (`hotkeys.rs`).
#[cfg(feature = "debug-ui")]
const DEBUG_HOVER: &str = "Open or close the debugger";

impl CocoApp {
    /// The VM window's toolbar: the transport tiles (Start/Suspend/Stop/Reset), the
    /// quick-state group (`quick_states.rs`), and a VM-only Debug tile. Keyboard/aspect
    /// controls live in menus, so aren't duplicated here.
    /// Start is only live while suspended (it resumes); Suspend, Reset and Debug only while
    /// running; Stop always.
    pub(crate) fn toolbar_ui(&mut self, ui: &mut egui::Ui) {
        let controllable = !self.suspended;
        // Explicit margin, kept in sync with `crate::toolbar_height`'s
        // window-sizing math.
        let frame = egui::Frame::side_top_panel(ui.style()).inner_margin(egui::Margin::symmetric(
            TOOLBAR_PANEL_MARGIN_X,
            TOOLBAR_PANEL_MARGIN_Y,
        ));
        egui::Panel::top("toolbar")
            .frame(frame)
            .exact_size(toolbar_height(self.toolbar_icons_only))
            .show(ui, |ui| {
                let icons_only = self.toolbar_icons_only;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = BUTTON_GAP;

                    if toolbar_button(ui, PLAY_GLYPH, START_LABEL, self.suspended, icons_only)
                        .on_hover_text(RESUME_HOVER)
                        .on_disabled_hover_text(START_DISABLED_HOVER)
                        .clicked()
                    {
                        self.pending_resume = true;
                    }

                    if toolbar_button(ui, SUSPEND_GLYPH, SUSPEND_LABEL, controllable, icons_only)
                        .on_hover_text(SUSPEND_HOVER)
                        .on_disabled_hover_text(SUSPEND_DISABLED_HOVER)
                        .clicked()
                    {
                        self.pending_suspend = true;
                    }

                    // Route through the window's close request so running machines offer the
                    // same suspend-or-shut-down choice as the close box.
                    let stop_hover = if controllable {
                        STOP_HOVER
                    } else {
                        STOP_SUSPENDED_HOVER
                    };
                    if toolbar_button(ui, STOP_GLYPH, STOP_LABEL, true, icons_only)
                        .on_hover_text(stop_hover)
                        .clicked()
                    {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }

                    if toolbar_button(ui, RESET_GLYPH, RESET_LABEL, controllable, icons_only)
                        .on_hover_text(RESET_HOVER)
                        .on_disabled_hover_text(RESET_DISABLED_HOVER)
                        .clicked()
                    {
                        self.machine.reset();
                    }

                    self.quick_state_group(ui, icons_only, debug_tile_reserve(ui, icons_only));

                    #[cfg(feature = "debug-ui")]
                    {
                        toolbar_separator(ui);

                        // Same toggle as the Debugger hotkey; hover text formats it per-platform.
                        let debug_hover = format!(
                            "{DEBUG_HOVER} ({})",
                            ui.ctx().format_shortcut(&self.hotkeys.debugger.shortcut())
                        );
                        if toolbar_button(ui, DEBUG_GLYPH, DEBUG_LABEL, controllable, icons_only)
                            .on_hover_text(debug_hover)
                            .clicked()
                        {
                            self.debugger.toggle();
                        }
                    }
                });
            });
    }
}

/// Room the Debug tile after the quick-state group needs, so the group
/// collapses before it would push that tile off the row.
fn debug_tile_reserve(ui: &egui::Ui, icons_only: bool) -> f32 {
    if cfg!(feature = "debug-ui") {
        toolbar_separator_width(ui) + toolbar_button_width(ui, icons_only)
    } else {
        0.0
    }
}
