//! The 3D model download: the first time a machine launches or switches to
//! 3D and the launch check ([`crate::scene3d::check_launch`]) finds models
//! missing, the manager offers the 3D bundle (`--assets-3d-url`) in a modal
//! instead of the 3D error dialog (`manager/view_3d_gate.rs`). Once the
//! bundle is installed, the refused launches and switches run again. Cancel
//! drops them: the machines stay as they were, with no fallback to the flat
//! view. The bundle is never offered while [`crate::scene3d::ASSETS_DIR_ENV`]
//! points the gate at a local checkout, and the first run never asks for it
//! (`startup::missing_assets`).

use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use eframe::egui;

use super::ManagerApp;
use super::asset_downloads::{Download, PROGRESS_REPAINT_INTERVAL, Source};
use super::view_3d_gate::View3DAttempt;
use crate::download::{self, Progress};
use crate::scene3d::ASSETS_SUBDIR;

/// The dialog's heading.
pub(super) const DIALOG_TITLE: &str = "Download the 3D models";
/// What the dialog asks before fetching anything.
pub(super) const PROMPT_TEXT: &str = "The 3D view needs models of the computer and its \
     peripherals, which CoCoVM downloads separately.";
/// The paragraph naming a machine waiting on the download.
const WAITING_LAUNCH: &str = "launches in 3D once they are installed.";
const WAITING_SWITCH: &str = "switches to 3D once they are installed.";
/// Shown after a failed attempt, above its details.
pub(super) const FAILED_TEXT: &str = "Download failed. Try again.";
/// The details of an attempt that downloaded fine but left models missing.
pub(super) const INCOMPLETE_TEXT: &str = "the downloaded bundle did not provide every 3D model";
pub(super) const DOWNLOAD_LABEL: &str = "Download";
pub(super) const RETRY_LABEL: &str = "Try again";
pub(super) const CANCEL_LABEL: &str = "Cancel";
pub(super) const DOWNLOADING_LABEL: &str = "Downloading and installing…";
const DIALOG_WIDTH: f32 = 420.0;
const TEXT_GAP: f32 = 6.0;

/// Where the 3D bundle comes from and unpacks to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Bundle3D {
    /// The bundle's URL (`--assets-3d-url`).
    pub(crate) url: String,
    /// The assets directory (`paths::assets_dir`) the bundle's
    /// [`crate::scene3d::ASSETS_SUBDIR`] entries unpack into.
    pub(crate) install_dir: PathBuf,
}

impl Bundle3D {
    /// The bundle the manager offers: `None` when `override_dir` (the
    /// [`crate::scene3d::ASSETS_DIR_ENV`] value) is set and non-empty, since
    /// the gate then reads a local checkout the download would not fill,
    /// and when there is no assets directory (no home directory).
    pub(crate) fn offered(
        override_dir: Option<&OsStr>,
        assets_dir: Option<PathBuf>,
        url: String,
    ) -> Option<Self> {
        if override_dir.is_some_and(|dir| !dir.is_empty()) {
            return None;
        }
        Some(Self {
            url,
            install_dir: assets_dir?,
        })
    }

    /// The 3D asset directory the bundle fills.
    fn root(&self) -> PathBuf {
        self.install_dir.join(ASSETS_SUBDIR)
    }
}

/// Downloads the bundle at `url` and unpacks it into `install_dir` with
/// [`unpack_bundle`], streaming; received bytes are counted into `progress`.
fn download_and_unpack_bundle(
    url: &str,
    install_dir: &Path,
    progress: Arc<Progress>,
) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(install_dir)?;
    unpack_bundle(download::open(url, progress)?, install_dir)
}

/// Unpacks the gzipped tar stream in `reader` into `install_dir`, entry by
/// entry. The assets directory also holds the ROMs and cartridges the
/// emulator runs, so an entry [`check_entry`] rejects (outside
/// [`ASSETS_SUBDIR`], through `..`, or a link, which could point a later
/// entry outside it) stops the unpack with an error before it is written.
pub(super) fn unpack_bundle(reader: impl Read, install_dir: &Path) -> Result<(), Box<dyn Error>> {
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(reader));
    for entry in archive.entries()? {
        let mut entry = entry?;
        check_entry(&entry.path()?, entry.header().entry_type())?;
        entry.unpack_in(install_dir)?;
    }
    Ok(())
}

/// Accepts a bundle entry only when it is a regular file or a directory
/// whose path is plain names under [`ASSETS_SUBDIR`].
fn check_entry(path: &Path, kind: tar::EntryType) -> Result<(), String> {
    let plain = path
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if !plain || !path.starts_with(ASSETS_SUBDIR) {
        return Err(format!(
            "the bundle has {} outside {ASSETS_SUBDIR}/",
            path.display()
        ));
    }
    if !(kind.is_file() || kind.is_dir()) {
        return Err(format!(
            "the bundle has {}, which is not a file or a directory",
            path.display()
        ));
    }
    Ok(())
}

/// A refused launch or switch that runs again once the bundle is installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Retry {
    /// The machine's slug: two machines can share a display name.
    pub(crate) slug: String,
    /// The machine's display name, for the dialog.
    pub(crate) name: String,
    pub(crate) attempt: View3DAttempt,
}

impl Retry {
    /// The dialog's paragraph naming the waiting machine.
    pub(super) fn sentence(&self) -> String {
        let waiting = match self.attempt {
            View3DAttempt::Launch => WAITING_LAUNCH,
            View3DAttempt::Switch => WAITING_SWITCH,
        };
        format!("\"{}\" {waiting}", self.name)
    }
}

/// What one dialog frame resolved to.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Pending,
    /// Every model is installed: the retries run.
    Installed,
    /// The user declined: the retries are dropped.
    Cancelled,
}

/// The open dialog, held in [`ManagerApp::assets_3d_dialog`].
pub(crate) struct Assets3DDialog {
    bundle: Bundle3D,
    /// The machines waiting on the download, oldest first, each once.
    pub(crate) retries: Vec<Retry>,
    /// The latest attempt's download; `None` before the first.
    download: Option<Download>,
    /// Failure from the last attempt, shown for a retry.
    error: Option<String>,
}

impl Assets3DDialog {
    pub(crate) fn new(bundle: Bundle3D) -> Self {
        Self {
            bundle,
            retries: Vec::new(),
            download: None,
            error: None,
        }
    }

    /// Queues `retry`, replacing an earlier one for the same machine.
    pub(super) fn add_retry(&mut self, retry: Retry) {
        match self
            .retries
            .iter_mut()
            .find(|listed| listed.slug == retry.slug)
        {
            Some(listed) => *listed = retry,
            None => self.retries.push(retry),
        }
    }

    fn downloading(&self) -> bool {
        self.download.as_ref().is_some_and(Download::is_running)
    }

    fn missing(&self) -> bool {
        !crate::startup::missing_3d_assets(&self.bundle.root()).is_empty()
    }

    /// Folds a finished download's result in. Returns whether the bundle is
    /// now installed; a download that leaves models missing reads as a
    /// failure.
    fn poll(&mut self) -> bool {
        let Some(download) = self.download.as_mut().filter(|d| d.is_running()) else {
            return false;
        };
        download.poll();
        if download.is_running() {
            return false;
        }
        if !self.missing() {
            return true;
        }
        self.error = Some(self.failure_details());
        false
    }

    /// The finished attempt's download error, or that it left models missing.
    fn failure_details(&self) -> String {
        match self.download.as_ref().and_then(Download::error) {
            Some(error) => format!("{}: {error}", Source::Bundle3D.label()),
            None => INCOMPLETE_TEXT.to_string(),
        }
    }

    /// Starts the download thread. Returns `false` when no model is missing
    /// any more, so there is nothing to wait for.
    fn start_download(&mut self, ctx: &egui::Context) -> bool {
        if !self.missing() {
            return false;
        }
        let Bundle3D { url, install_dir } = self.bundle.clone();
        self.download = Some(Download::start(Source::Bundle3D, ctx, move |progress| {
            download_and_unpack_bundle(&url, &install_dir, progress).map_err(|e| e.to_string())
        }));
        self.error = None;
        true
    }

    /// Draws the modal for one frame. Esc and a click outside cancel it,
    /// except while the download runs.
    pub(super) fn draw(&mut self, ctx: &egui::Context) -> Verdict {
        if self.poll() {
            return Verdict::Installed;
        }
        if self.downloading() {
            ctx.request_repaint_after(PROGRESS_REPAINT_INTERVAL);
        }
        let modal = egui::Modal::new(egui::Id::unique("assets_3d_dialog"))
            .show(ctx, |ui| self.draw_contents(ui));
        if modal.inner == Verdict::Pending && modal.should_close() && !self.downloading() {
            return Verdict::Cancelled;
        }
        modal.inner
    }

    fn draw_contents(&mut self, ui: &mut egui::Ui) -> Verdict {
        ui.set_width(DIALOG_WIDTH);
        ui.spacing_mut().item_spacing.y = TEXT_GAP;
        ui.heading(DIALOG_TITLE);
        ui.label(PROMPT_TEXT);
        for retry in &self.retries {
            ui.label(retry.sentence());
        }
        if let Some(download) = &self.download {
            download.draw_bar(ui);
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, FAILED_TEXT);
            ui.collapsing("Show details", |ui| ui.label(error));
        }
        if self.downloading() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(DOWNLOADING_LABEL);
            });
            return Verdict::Pending;
        }
        self.draw_buttons(ui)
    }

    fn draw_buttons(&mut self, ui: &mut egui::Ui) -> Verdict {
        let mut verdict = Verdict::Pending;
        ui.horizontal(|ui| {
            let label = if self.error.is_some() {
                RETRY_LABEL
            } else {
                DOWNLOAD_LABEL
            };
            if ui.button(label).clicked() && !self.start_download(ui.ctx()) {
                verdict = Verdict::Installed;
            }
            if ui.button(CANCEL_LABEL).clicked() {
                verdict = Verdict::Cancelled;
            }
        });
        verdict
    }
}

impl ManagerApp {
    /// Offers the 3D bundle for a launch or switch refused for missing
    /// models, queueing `retry` for when it is installed. Returns `false`
    /// when no bundle is offered ([`Bundle3D::offered`]): the caller then
    /// shows the refusal instead.
    pub(super) fn offer_3d_download(&mut self, retry: Retry) -> bool {
        let Some(bundle) = &self.assets_3d_bundle else {
            return false;
        };
        self.assets_3d_dialog
            .get_or_insert_with(|| Assets3DDialog::new(bundle.clone()))
            .add_retry(retry);
        true
    }

    /// Whether the open 3D model download will launch the machine `slug`
    /// once installed.
    pub(super) fn awaits_3d_launch(&self, slug: &str) -> bool {
        self.assets_3d_dialog.as_ref().is_some_and(|dialog| {
            dialog
                .retries
                .iter()
                .any(|retry| retry.slug == slug && retry.attempt == View3DAttempt::Launch)
        })
    }

    /// Drives the dialog for one frame: an install closes it and reruns the
    /// queued launches and switches; Cancel closes it and drops them.
    pub(super) fn draw_assets_3d_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.assets_3d_dialog.as_mut() else {
            return;
        };
        match dialog.draw(ctx) {
            Verdict::Pending => {}
            Verdict::Cancelled => self.assets_3d_dialog = None,
            Verdict::Installed => {
                let retries = self
                    .assets_3d_dialog
                    .take()
                    .map(|dialog| dialog.retries)
                    .unwrap_or_default();
                for retry in retries {
                    self.run_3d_retry(&retry);
                }
            }
        }
    }

    /// Runs `retry` again: the launch, unless the machine has started
    /// since, or the switch, if the machine still runs. A refusal shows in
    /// the 3D error dialog as usual.
    pub(super) fn run_3d_retry(&mut self, retry: &Retry) {
        let Some(index) = self.entry_index(&retry.slug) else {
            return;
        };
        match retry.attempt {
            View3DAttempt::Launch => {
                if let Err(error) = self.start_entry(index) {
                    self.entries[index].launch_error = Some(error);
                }
            }
            View3DAttempt::Switch => {
                if self.entries[index].is_running() {
                    self.switch_view_3d(index, true);
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "assets_3d_test.rs"]
mod tests;

#[cfg(test)]
#[path = "assets_3d_dialog_test.rs"]
mod dialog_tests;
