//! The 3D launch gate's manager side: a machine set to launch in 3D
//! (`[ui].view_3d`) whose configuration [`crate::scene3d::check_launch`]
//! rejects does not launch, and an error dialog names what is missing for
//! each refused machine. The VM window's Display menu switches a running
//! machine between the views through the same check
//! ([`ManagerApp::switch_view_3d`]): a refused switch leaves it flat and
//! opens the same dialog. A refusal for missing models offers the 3D
//! bundle download instead, when there is one (`manager/assets_3d.rs`).
//! There is no fallback to the flat view while the 3D view is in
//! development. A configuration that passes still launches flat until the
//! 3D renderer exists.

use eframe::egui;

use crate::machine_def::MachineDef;
use crate::scene3d::{Asset, LaunchError, check_launch};

use super::ManagerApp;
use super::assets_3d::Retry;

/// The dialog's heading.
pub(super) const DIALOG_TITLE: &str = "Cannot launch in 3D";
/// The dialog's heading when it lists only refused switches.
pub(super) const SWITCH_DIALOG_TITLE: &str = "Cannot switch to 3D";
/// The dialog's advice, after the error.
pub(super) const DIALOG_HINT: &str =
    "Turn off \"3D view\" on the Display tab to launch it in the flat view.";
/// The dialog's dismiss button.
pub(super) const DIALOG_OK: &str = "OK";
const DIALOG_WIDTH: f32 = 420.0;

/// A refused 3D launch or switch, shown by
/// [`ManagerApp::draw_view_3d_errors`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct View3DError {
    /// The refused entry's slug: two machines can share a display name.
    pub(crate) slug: String,
    /// The machine's display name.
    pub(crate) name: String,
    pub(crate) error: LaunchError,
    pub(crate) attempt: View3DAttempt,
}

/// What the refused machine tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum View3DAttempt {
    /// A launch with `[ui].view_3d` set.
    Launch,
    /// A running machine's switch from the flat view.
    Switch,
}

impl View3DError {
    /// The text the entry's `launch_error` carries.
    pub(crate) fn launch_error(&self) -> String {
        format!("{DIALOG_TITLE}: {}", self.error)
    }

    /// The dialog's paragraph naming the machine.
    fn sentence(&self) -> String {
        match self.attempt {
            View3DAttempt::Launch => format!(
                "\"{}\" is set to launch in the 3D view, which cannot show it yet.",
                self.name
            ),
            View3DAttempt::Switch => format!(
                "\"{}\" stays in the flat view: the 3D view cannot show it yet.",
                self.name
            ),
        }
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
            attempt: View3DAttempt::Launch,
        };
        self.entries[index].launch_error = Some(refused.launch_error());
        self.refuse_view_3d(refused);
        false
    }

    /// Switches running `entries[index]` to the 3D view (`on`) or back to
    /// the flat one, and saves the choice to its `[ui].view_3d`. A switch to
    /// 3D runs the launch check first: a refusal changes nothing and opens
    /// the dialog.
    pub(super) fn switch_view_3d(&mut self, index: usize, on: bool) {
        if self.entries[index].def.ui.view_3d == on {
            return;
        }
        if on {
            let entry = &self.entries[index];
            if let Err(error) = check_launch(&entry.def, self.assets_3d_dir.as_deref()) {
                self.refuse_view_3d(View3DError {
                    slug: entry.slug.clone(),
                    name: entry.def.name.clone(),
                    error,
                    attempt: View3DAttempt::Switch,
                });
                return;
            }
        }
        self.entries[index].def.ui.view_3d = on;
        if let Some(edit) = self.edit.as_mut()
            && edit.slug == self.entries[index].slug
        {
            edit.form.view_3d = on;
        }
        self.save_entry_def(index);
    }

    /// Reports `refused`: a refusal for missing models only offers the 3D
    /// bundle (`manager/assets_3d.rs`) when there is one to offer and it
    /// carries one of them (it has no ROM pak model); any other goes to the
    /// error dialog.
    fn refuse_view_3d(&mut self, refused: View3DError) {
        let bundle_helps = matches!(
            &refused.error,
            LaunchError::MissingAssets { assets, .. }
                if assets.iter().any(|asset| Asset::ALL.contains(asset))
        );
        if bundle_helps
            && self.offer_3d_download(Retry {
                slug: refused.slug.clone(),
                name: refused.name.clone(),
                attempt: refused.attempt,
            })
        {
            return;
        }
        self.list_view_3d_error(refused);
    }

    /// Records `refused` for the dialog.
    fn list_view_3d_error(&mut self, refused: View3DError) {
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
    }

    /// The modal for [`Self::view_3d_errors`], while any is recorded: one
    /// paragraph per refused machine. OK, Esc and a click outside dismiss it
    /// and clear them all.
    pub(super) fn draw_view_3d_errors(&mut self, ctx: &egui::Context) {
        if self.view_3d_errors.is_empty() {
            return;
        }
        let mut ok = false;
        let any_launch = self
            .view_3d_errors
            .iter()
            .any(|refused| refused.attempt == View3DAttempt::Launch);
        let modal = egui::Modal::new(egui::Id::unique("view_3d_launch_error")).show(ctx, |ui| {
            ui.set_width(DIALOG_WIDTH);
            ui.heading(if any_launch {
                DIALOG_TITLE
            } else {
                SWITCH_DIALOG_TITLE
            });
            for refused in &self.view_3d_errors {
                ui.label(refused.sentence());
                ui.colored_label(ui.visuals().error_fg_color, refused.error.to_string());
            }
            if any_launch {
                ui.label(DIALOG_HINT);
            }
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
