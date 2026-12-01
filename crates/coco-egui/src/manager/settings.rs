//! The Settings dialog behind the toolbar's ⚙ tile (`manager/toolbar.rs`):
//! edits the global `config.toml` in place. Follows the delete
//! confirmation's `egui::Modal` pattern (`manager/delete.rs`); write-back
//! goes through [`config::save_file`], which preserves the file's comments
//! and any hand-added keys.

use std::num::NonZeroU32;
use std::path::Path;

use eframe::egui;

use crate::cli::LogLevel;
use crate::config::{self, FileConfig, ManagerSort};
use crate::control::DEFAULT_PORT;
use crate::hotkeys::{DEFAULT_HOTKEYS, Hotkey, HotkeyAction, Hotkeys};
use crate::scene3d::{DEFAULT_ROOM_STYLE, RoomStyle};

use super::{ManagerApp, NO_CONFIG_DIR};

mod hotkeys;
mod layout;
pub(crate) mod templates;
use hotkeys::HotkeyEditor;
use templates::TemplatesDraft;

const DISABLED_CONTROL_PORT: u16 = 0;

/// The dialog's edited draft, plus the error from the last failed load or
/// save (shown inline until the next attempt).
pub(crate) struct SettingsDialog {
    log_level: LogLevel,
    mcp_enabled: bool,
    /// Positive port draft, retained when the checkbox is cleared.
    control_port: u16,
    /// Effective port as opened; Save only moves the listener when the user
    /// changed it here, so an unrelated save never retries a failed bind.
    opened_control_port: u16,
    assets_url: String,
    eou_url: String,
    toolbar_icons_only: bool,
    status_bar_icons_only: bool,
    welcome_image_cycle: bool,
    /// Plain `u32` so `DragValue` can edit it; the layout's nonzero range
    /// keeps it nonzero.
    welcome_image_cycle_secs: u32,
    welcome_image_shuffle: bool,
    /// Saved only; the check reads it at the next launch.
    check_for_updates: bool,
    /// Saved only; nothing draws the 3D room yet.
    room_style: RoomStyle,
    hotkey_editor: HotkeyEditor,
    /// The Templates tab's renames and deletes, applied on Save.
    templates: TemplatesDraft,
    tab: SettingsTab,
    /// Preserved unchanged because the machine-list control owns this key.
    manager_sort: Option<ManagerSort>,
    error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum SettingsTab {
    General,
    Hotkeys,
    McpServer,
    Advanced,
    Templates,
}

/// What [`SettingsDialog::draw`]'s button row asked for this frame.
enum SettingsAction {
    None,
    Save,
    Cancel,
}

impl SettingsDialog {
    /// Opens with `path`'s current file values, falling through to the
    /// built-in default for anything the file doesn't set. When `path`'s
    /// file can't be read or parsed, opens with the built-in defaults and
    /// shows the load error instead.
    fn open(path: Option<&Path>) -> Self {
        match config::load(path) {
            Ok(file) => Self::from_file(file, None),
            Err(e) => Self::from_file(FileConfig::default(), Some(e)),
        }
    }

    fn from_file(file: FileConfig, error: Option<String>) -> Self {
        let control_port = file.control_port.unwrap_or(DEFAULT_PORT);
        let hotkeys = file.hotkeys();
        Self {
            log_level: file.log_level.unwrap_or(config::DEFAULT_LOG_LEVEL),
            mcp_enabled: control_port != DISABLED_CONTROL_PORT,
            control_port: if control_port == DISABLED_CONTROL_PORT {
                DEFAULT_PORT
            } else {
                control_port
            },
            opened_control_port: control_port,
            assets_url: file
                .assets_url
                .unwrap_or_else(|| crate::startup::DEFAULT_ASSETS_URL.to_string()),
            eou_url: file
                .eou_url
                .unwrap_or_else(|| crate::nitros9::EOU_URL.to_string()),
            toolbar_icons_only: file
                .toolbar_icons_only
                .unwrap_or(config::DEFAULT_TOOLBAR_ICONS_ONLY),
            status_bar_icons_only: file
                .status_bar_icons_only
                .unwrap_or(config::DEFAULT_STATUS_BAR_ICONS_ONLY),
            welcome_image_cycle: file
                .welcome_image_cycle
                .unwrap_or(config::DEFAULT_WELCOME_IMAGE_CYCLE),
            welcome_image_cycle_secs: file
                .welcome_image_cycle_secs
                .unwrap_or(config::DEFAULT_WELCOME_IMAGE_CYCLE_SECS)
                .get(),
            welcome_image_shuffle: file
                .welcome_image_shuffle
                .unwrap_or(config::DEFAULT_WELCOME_IMAGE_SHUFFLE),
            check_for_updates: file
                .check_for_updates
                .unwrap_or(config::DEFAULT_CHECK_FOR_UPDATES),
            room_style: file.room_style.unwrap_or(DEFAULT_ROOM_STYLE),
            hotkey_editor: HotkeyEditor::new(hotkeys),
            templates: TemplatesDraft::default(),
            tab: SettingsTab::General,
            manager_sort: file.manager_sort,
            error,
        }
    }

    /// [`Self::eou_url`] as it takes effect: the default when emptied.
    fn effective_eou_url(&self) -> String {
        url_override(&self.eou_url, crate::nitros9::EOU_URL)
            .unwrap_or_else(|| crate::nitros9::EOU_URL.to_string())
    }

    fn effective_control_port(&self) -> u16 {
        if self.mcp_enabled {
            self.control_port
        } else {
            DISABLED_CONTROL_PORT
        }
    }

    /// `Some(value)` only where `value` differs from the built-in default,
    /// so a field the user never touched keeps tracking future defaults
    /// instead of pinning today's value into the file.
    fn to_file_config(&self) -> FileConfig {
        let control_port = self.effective_control_port();
        let hotkeys = &self.hotkey_editor.hotkeys;
        let changed = |hotkey: Hotkey, default: Hotkey| (hotkey != default).then_some(hotkey);
        // The `hotkey_*` fields are filled in below, one per action.
        let mut file = FileConfig {
            log_level: (self.log_level != config::DEFAULT_LOG_LEVEL).then_some(self.log_level),
            control_port: (control_port != DEFAULT_PORT).then_some(control_port),
            assets_url: url_override(&self.assets_url, crate::startup::DEFAULT_ASSETS_URL),
            eou_url: url_override(&self.eou_url, crate::nitros9::EOU_URL),
            toolbar_icons_only: (self.toolbar_icons_only != config::DEFAULT_TOOLBAR_ICONS_ONLY)
                .then_some(self.toolbar_icons_only),
            status_bar_icons_only: (self.status_bar_icons_only
                != config::DEFAULT_STATUS_BAR_ICONS_ONLY)
                .then_some(self.status_bar_icons_only),
            welcome_image_cycle: (self.welcome_image_cycle != config::DEFAULT_WELCOME_IMAGE_CYCLE)
                .then_some(self.welcome_image_cycle),
            welcome_image_cycle_secs: NonZeroU32::new(self.welcome_image_cycle_secs)
                .filter(|secs| *secs != config::DEFAULT_WELCOME_IMAGE_CYCLE_SECS),
            welcome_image_shuffle: (self.welcome_image_shuffle
                != config::DEFAULT_WELCOME_IMAGE_SHUFFLE)
                .then_some(self.welcome_image_shuffle),
            check_for_updates: (self.check_for_updates != config::DEFAULT_CHECK_FOR_UPDATES)
                .then_some(self.check_for_updates),
            manager_sort: self.manager_sort,
            room_style: (self.room_style != DEFAULT_ROOM_STYLE).then_some(self.room_style),
            ..FileConfig::default()
        };
        for action in HotkeyAction::all() {
            file.set_hotkey(
                action,
                changed(hotkeys.get(action), DEFAULT_HOTKEYS.get(action)),
            );
        }
        file
    }
}

impl ManagerApp {
    /// Opens the Settings dialog, seeded from [`ManagerApp::config_path`]'s
    /// current file (toolbar's ⚙ tile).
    pub(super) fn open_settings_dialog(&mut self) {
        self.templates.reload();
        let mut dialog = SettingsDialog::open(self.config_path.as_deref());
        dialog.templates = TemplatesDraft::new(&self.templates.list);
        self.settings = Some(dialog);
    }

    /// The Settings modal, drawn once per `update()` while
    /// [`ManagerApp::settings`] is `Some`. Esc, Cancel, and a click outside
    /// all dismiss without saving.
    pub(super) fn draw_settings_dialog(&mut self, ctx: &egui::Context) {
        if self.settings.is_none() {
            return;
        }
        let mut action = SettingsAction::None;
        let modal = egui::Modal::new(egui::Id::unique("settings_dialog"))
            .frame(layout::dialog_frame(ctx))
            .show(ctx, |ui| {
                if let Some(dialog) = &mut self.settings {
                    action = dialog.draw(ui);
                }
            });
        self.reveal_requested_template();
        match action {
            SettingsAction::None => {}
            SettingsAction::Cancel => self.settings = None,
            SettingsAction::Save => self.commit_settings(ctx),
        }
        if modal.should_close() {
            self.settings = None;
        }
    }

    /// The Templates tab's Show in … click of this frame, if any; a failure
    /// shows in the dialog.
    fn reveal_requested_template(&mut self) {
        let Some(slug) = self
            .settings
            .as_mut()
            .and_then(|dialog| dialog.templates.reveal.take())
        else {
            return;
        };
        if let Err(e) = self.reveal_template(&slug)
            && let Some(dialog) = &mut self.settings
        {
            dialog.error = Some(e);
        }
    }

    /// Saves the draft and closes the dialog; applies the icons-only toggles,
    /// the welcome-image cycle, the hotkeys, `eou_url`, `log_level` and
    /// `control_port` live unless a CLI/env override wins, then the
    /// Templates tab's edits. A failure shows in the dialog, which stays
    /// open with the old listener and the template edits that failed.
    fn commit_settings(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &mut self.settings else {
            return;
        };
        // Reset can bring back a default another action has since taken.
        if let Err(e) = dialog.hotkey_editor.hotkeys.check_distinct() {
            dialog.error = Some(e);
            return;
        }
        let template_edits = match dialog.templates.edits() {
            Ok(edits) => edits,
            Err(e) => {
                dialog.error = Some(e);
                return;
            }
        };
        let file = dialog.to_file_config();
        let live = LiveSettings::from_dialog(dialog);
        let log_level = (!self.log_level_overridden).then_some(dialog.log_level);
        let control_port = dialog.effective_control_port();
        let port_change = (control_port != dialog.opened_control_port
            && !self.control_port_overridden)
            .then_some(control_port);
        let result = match self.config_path.as_deref() {
            Some(path) => config::save_file(path, &file),
            None => Err(NO_CONFIG_DIR.to_string()),
        }
        .and_then(|()| {
            self.apply_live_settings(&live);
            if let Some(level) = log_level {
                self.relevel_logging(level)?;
            }
            port_change.map_or(Ok(()), |port| self.move_control_port(port, ctx))
        })
        .and_then(|()| self.apply_template_edits(&template_edits));
        match result {
            Ok(()) => self.settings = None,
            Err(e) => {
                if let Some(dialog) = &mut self.settings {
                    dialog.templates.sync(&self.templates.list);
                    dialog.error = Some(e);
                }
            }
        }
    }

    /// Rebind the control server to `port`, and take it as the open
    /// dialog's port: a failed template edit keeps the dialog open, and its
    /// next Save compares with the port the listener is on now.
    fn move_control_port(&mut self, port: u16, ctx: &egui::Context) -> Result<(), String> {
        self.rebind_control(port, ctx)?;
        if let Some(dialog) = &mut self.settings {
            dialog.opened_control_port = port;
        }
        Ok(())
    }

    /// Swap the live log filter to `level` through [`ManagerApp::log_reload`];
    /// a no-op without one (tests).
    fn relevel_logging(&self, level: LogLevel) -> Result<(), String> {
        let Some(handle) = &self.log_reload else {
            return Ok(());
        };
        handle
            .reload(crate::startup::log_filter(level.into()))
            .map_err(|e| format!("could not change the log level: {e}"))
    }

    /// The settings that take effect without a restart, skipping any the
    /// CLI/env overrode. Re-arms the welcome-image timer so a new interval
    /// counts from now rather than from the old deadline.
    fn apply_live_settings(&mut self, live: &LiveSettings) {
        if !self.toolbar_icons_only_overridden {
            self.toolbar_icons_only = live.toolbar_icons_only;
        }
        if !self.status_bar_icons_only_overridden {
            self.status_bar_icons_only = live.status_bar_icons_only;
        }
        let welcome = &mut self.welcome_image;
        if !welcome.cycle_overridden {
            welcome.cycle = live.welcome_image_cycle;
        }
        if !welcome.cycle_secs_overridden
            && let Some(secs) = live.welcome_image_cycle_secs
        {
            welcome.cycle_secs = secs;
        }
        if !welcome.shuffle_overridden {
            welcome.shuffle = live.welcome_image_shuffle;
        }
        welcome.rearm();
        self.hotkeys = live.hotkeys;
        self.room_style = live.room_style;
        if !self.eou_url_overridden {
            self.eou_url.clone_from(&live.eou_url);
        }
    }
}

/// A URL field's draft for `config.toml`, trimmed: `None` when it is the
/// built-in `default`, or emptied, which reads as "reset to default", not
/// "set to ''".
fn url_override(draft: &str, default: &str) -> Option<String> {
    let draft = draft.trim();
    (!draft.is_empty() && draft != default).then(|| draft.to_string())
}

/// The draft values [`ManagerApp::apply_live_settings`] copies onto the
/// manager, read out of the dialog before the save borrows `self`.
struct LiveSettings {
    toolbar_icons_only: bool,
    status_bar_icons_only: bool,
    welcome_image_cycle: bool,
    /// `None` only for a zero draft, which the DragValue range never produces.
    welcome_image_cycle_secs: Option<NonZeroU32>,
    welcome_image_shuffle: bool,
    hotkeys: Hotkeys,
    room_style: RoomStyle,
    /// Where the New Machine dialog's next NitrOS-9 EOU download comes from.
    eou_url: String,
}

impl LiveSettings {
    fn from_dialog(dialog: &SettingsDialog) -> Self {
        Self {
            toolbar_icons_only: dialog.toolbar_icons_only,
            status_bar_icons_only: dialog.status_bar_icons_only,
            welcome_image_cycle: dialog.welcome_image_cycle,
            welcome_image_cycle_secs: NonZeroU32::new(dialog.welcome_image_cycle_secs),
            welcome_image_shuffle: dialog.welcome_image_shuffle,
            hotkeys: dialog.hotkey_editor.hotkeys,
            room_style: dialog.room_style,
            eou_url: dialog.effective_eou_url(),
        }
    }
}

#[cfg(test)]
#[path = "settings_test.rs"]
mod tests;
