//! The 3D launch gate's manager side: a machine set to launch in 3D
//! (`[ui].view_3d`) whose configuration [`crate::scene3d::check_launch`]
//! rejects does not launch, and an error dialog names what is missing for
//! each refused machine.
//! There is no fallback to the flat view while the 3D view is in
//! development. A configuration that passes still launches flat until the
//! 3D renderer exists.

use eframe::egui;

use crate::machine_def::MachineDef;
use crate::scene3d::{LaunchError, check_launch};

use super::ManagerApp;

/// The dialog's heading.
pub(super) const DIALOG_TITLE: &str = "Cannot launch in 3D";
/// The dialog's advice, after the error.
pub(super) const DIALOG_HINT: &str =
    "Turn off \"3D view\" on the Display tab to launch it in the flat view.";
/// The dialog's dismiss button.
pub(super) const DIALOG_OK: &str = "OK";
const DIALOG_WIDTH: f32 = 420.0;

/// A refused 3D launch, shown by [`ManagerApp::draw_view_3d_errors`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct View3DError {
    /// The refused entry's slug: two machines can share a display name.
    pub(crate) slug: String,
    /// The machine's display name.
    pub(crate) name: String,
    pub(crate) error: LaunchError,
}

impl View3DError {
    /// The text the entry's `launch_error` carries.
    pub(crate) fn launch_error(&self) -> String {
        format!("{DIALOG_TITLE}: {}", self.error)
    }
}

impl ManagerApp {
    /// Checks `def`, about to launch as `entries[index]`, against the 3D
    /// gate. On a refusal, records it in the entry's `launch_error` and
    /// opens the dialog, and returns false.
    pub(super) fn pass_view_3d_gate(&mut self, index: usize, def: &MachineDef) -> bool {
        if !def.ui.view_3d {
            return true;
        }
        let Err(error) = check_launch(def, self.assets_3d_dir.as_deref()) else {
            return true;
        };
        let refused = View3DError {
            slug: self.entries[index].slug.clone(),
            name: def.name.clone(),
            error,
        };
        self.entries[index].launch_error = Some(refused.launch_error());
        // A bulk Start refuses one machine after another before the dialog
        // draws: each machine is listed once, with its latest refusal.
        match self
            .view_3d_errors
            .iter_mut()
            .find(|listed| listed.slug == refused.slug)
        {
            Some(listed) => *listed = refused,
            None => self.view_3d_errors.push(refused),
        }
        false
    }

    /// The modal for [`Self::view_3d_errors`], while any is recorded: one
    /// paragraph per refused machine. OK, Esc and a click outside dismiss it
    /// and clear them all.
    pub(super) fn draw_view_3d_errors(&mut self, ctx: &egui::Context) {
        if self.view_3d_errors.is_empty() {
            return;
        }
        let mut ok = false;
        let modal = egui::Modal::new(egui::Id::unique("view_3d_launch_error")).show(ctx, |ui| {
            ui.set_width(DIALOG_WIDTH);
            ui.heading(DIALOG_TITLE);
            for refused in &self.view_3d_errors {
                ui.label(format!(
                    "\"{}\" is set to launch in the 3D view, which cannot show it yet.",
                    refused.name
                ));
                ui.colored_label(ui.visuals().error_fg_color, refused.error.to_string());
            }
            ui.label(DIALOG_HINT);
            ok = ui.button(DIALOG_OK).clicked();
        });
        if ok || modal.should_close() {
            self.view_3d_errors.clear();
        }
    }
}

#[cfg(test)]
#[path = "view_3d_gate_test.rs"]
mod tests;
