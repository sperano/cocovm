//! Confirm a running VM window's close request before discarding its state.

use eframe::egui;

use super::ManagerApp;
use super::exit::ExitAction;

const DIALOG_WIDTH: f32 = 440.0;

#[derive(Default)]
pub(super) struct VmCloseState {
    choice: Option<VmCloseChoice>,
}

struct VmCloseChoice {
    session: u64,
    action: ExitAction,
    error: Option<String>,
    retry_shutdown: bool,
}

impl VmCloseState {
    pub(super) fn is_pending(&self) -> bool {
        self.choice.is_some()
    }

    pub(super) fn clear(&mut self) {
        self.choice = None;
    }

    fn request(&mut self, session: u64) {
        self.choice.get_or_insert(VmCloseChoice {
            session,
            action: ExitAction::default(),
            error: None,
            retry_shutdown: false,
        });
    }
}

impl ManagerApp {
    pub(super) fn request_vm_close(&mut self, index: usize) {
        if self.entries[index].suspended {
            self.close_vm_window(index);
        } else if !self.exit.is_pending() {
            self.vm_close.request(self.entries[index].window_session);
        }
    }

    pub(super) fn draw_vm_close_confirmation(&mut self, ctx: &egui::Context) {
        let Some(choice) = self.vm_close.choice.as_ref() else {
            return;
        };
        let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.window_session == choice.session)
        else {
            self.vm_close.clear();
            return;
        };
        if !self.entries[index].is_running() && !choice.retry_shutdown {
            self.vm_close.clear();
            return;
        }
        self.draw_vm_close_modal(ctx, index);
    }

    fn draw_vm_close_modal(&mut self, ctx: &egui::Context, index: usize) {
        let mut cancel = false;
        let mut confirm = false;
        let modal = egui::Modal::new(egui::Id::unique("confirm_vm_close")).show(ctx, |ui| {
            ui.set_width(DIALOG_WIDTH);
            ui.heading(format!("Close {}?", self.entries[index].def.name));
            self.draw_vm_close_choice(ui);
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").clicked();
                confirm = ui.button("Close").clicked();
            });
        });
        if cancel || modal.should_close() {
            self.vm_close.clear();
        } else if confirm {
            self.commit_vm_close(index);
        }
    }

    fn draw_vm_close_choice(&mut self, ui: &mut egui::Ui) {
        let choice = self.vm_close.choice.as_mut().expect("close dialog is open");
        if choice.retry_shutdown {
            ui.label("Shut down: cleanup needs to be retried.");
        } else {
            ui.label("Suspend saves the machine's state so you can resume it later.");
            ui.label("Shut down turns off the machine. Unsaved work inside it is lost.");
            ui.horizontal(|ui| {
                ui.radio_value(&mut choice.action, ExitAction::Suspend, "Suspend and close");
                ui.radio_value(&mut choice.action, ExitAction::ShutDown, "Shut down");
            });
        }
        if let Some(error) = &choice.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }

    fn commit_vm_close(&mut self, index: usize) {
        let action = self
            .vm_close
            .choice
            .as_ref()
            .expect("close dialog is open")
            .action;
        match self.apply_exit_action(index, action) {
            Ok(()) => self.vm_close.clear(),
            Err(error) => {
                let choice = self.vm_close.choice.as_mut().expect("close dialog is open");
                choice.error = Some(error);
                choice.retry_shutdown =
                    action == ExitAction::ShutDown && !self.entries[index].is_running();
            }
        }
    }
}

#[cfg(test)]
#[path = "vm_close_test.rs"]
mod tests;
