//! Native OS windows for running VMs: [`ManagerApp::draw_running_vms`], one
//! immediate viewport per entry with a VM.

use eframe::egui;

use super::ManagerApp;

/// Default size of the embedded fallback's `egui::Window`
/// ([`embedded_vm_window`]) — deliberately much smaller than
/// [`vm_window_inner_size`]'s full native-window formula. That size (which
/// includes room for a toolbar/status bar this fallback never
/// draws) is often close to or larger than the *entire* embedded canvas, so
/// even anchored to a corner it can span most of the screen and silently
/// eat clicks meant for the manager's own panels underneath (topmost window
/// wins pointer routing at a given position). A small preview loses no
/// functionality: this fallback only ever shows the bare display, never chrome.
const EMBEDDED_FALLBACK_SIZE: egui::Vec2 = egui::vec2(320.0, 240.0);

/// Window size of a launched VM's own native OS window, sized for the
/// 4:3 image so it always fits.
fn vm_window_inner_size(icons_only: bool) -> egui::Vec2 {
    let img_h = coco_core::raster::CANVAS_H as f32 * crate::SCALE;
    let win_w = img_h * crate::TARGET_ASPECT;
    let win_h = img_h + crate::toolbar_height(icons_only) + crate::STATUS_BAR_H;
    egui::vec2(win_w, win_h)
}

/// The VM's own native OS window, full chrome included. A suspended window
/// (`vm.suspended`) shows the frozen frame under read-only chrome: nothing in
/// it may diverge the machine from the on-disk state. Returns whether the OS
/// close button was pressed.
fn native_vm_window(
    ctx: &egui::Context,
    vm: &mut crate::CocoApp,
    viewport_id: egui::ViewportId,
    builder: egui::ViewportBuilder,
) -> bool {
    ctx.show_viewport_immediate(viewport_id, builder, |ui, _class| {
        let repaint_delay = crate::app::scheduling::background_delay(ui.ctx());
        vm.window_ui(ui, repaint_delay);
        ui.ctx().input(|i| i.viewport().close_requested())
    })
}

/// Fallback for backends without native multi-window support (embedded
/// viewports): only the VM's display, in a small `egui::Window` over the
/// manager, never the chrome. Returns whether its close box was pressed.
fn embedded_vm_window(
    ctx: &egui::Context,
    vm: &mut crate::CocoApp,
    name: &str,
    window_session: u64,
    suspended: bool,
) -> bool {
    let repaint_delay = crate::app::scheduling::background_delay(ctx);
    if suspended {
        vm.upload_framebuffer_texture(ctx);
    } else {
        vm.step_emulation(ctx, repaint_delay);
    }
    let mut open = true;
    // Capped at EMBEDDED_FALLBACK_SIZE, not the native window's full size,
    // which would eat clicks meant for the manager's panels.
    egui::Window::new(crate::window_title(ctx, name))
        .id(egui::Id::unique(("vm-window-embedded", window_session)))
        .open(&mut open)
        .resizable(false)
        .default_size(EMBEDDED_FALLBACK_SIZE)
        .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-8.0, -8.0))
        .show(ctx, |ui| vm.draw_display(ui));
    !open
}

#[cfg(test)]
#[path = "vm_windows_test.rs"]
mod tests;

impl ManagerApp {
    /// One native OS window per running VM: an immediate viewport per
    /// entry, keyed by a runtime session id so egui reuses the same OS
    /// window across frames and machine renames. Called once per `ManagerApp::ui`, after
    /// the manager's own panels.
    pub(super) fn draw_running_vms(&mut self, ctx: &egui::Context) {
        // Indices suspended or resumed this frame, for `focus_first_failed_row`
        // later to focus the first failure.
        let mut acted: Vec<usize> = Vec::new();
        for i in 0..self.entries.len() {
            if self.entries[i].vm.is_none() {
                continue;
            }
            let name = self.entries[i].def.name.clone();
            let window_session = self.entries[i].window_session;
            let viewport_id = egui::ViewportId::from_hash_of(("vm-window", window_session));
            let inner_size = vm_window_inner_size(self.toolbar_icons_only);
            let builder = crate::window_builder(name.clone()).with_inner_size(inner_size);

            // Taken out of the entry so the closure can mutate it without conflicting with `self`.
            let mut vm = self.entries[i].vm.take().expect("checked Some above");
            let suspended = self.entries[i].suspended;
            vm.suspended = suspended;
            vm.toolbar_icons_only = self.toolbar_icons_only;
            vm.status_bar_icons_only = self.status_bar_icons_only;
            vm.hotkeys = self.hotkeys;
            vm.room_style = self.room_style;
            vm.view_3d = self.entries[i].def.ui.view_3d;
            let repaint = if ctx.embed_viewports() {
                ctx.viewport_id()
            } else {
                viewport_id
            };
            self.sync_scene_3d(i, &mut vm, ctx, repaint);
            let close_requested = if ctx.embed_viewports() {
                embedded_vm_window(ctx, &mut vm, &name, window_session, suspended)
            } else {
                native_vm_window(ctx, &mut vm, viewport_id, builder)
            };

            // Reads the requests here rather than threading them out of the
            // branch that can set them, so these `take`s are correct
            // regardless of which branch ran.
            let suspend_requested = std::mem::take(&mut vm.pending_suspend);
            let resume_requested = std::mem::take(&mut vm.pending_resume);
            let view_3d_requested = vm.pending_view_3d.take();
            self.entries[i].vm = Some(vm);
            if let Some(on) = view_3d_requested
                && !close_requested
            {
                self.switch_view_3d(i, on);
            }
            if close_requested {
                // Close wins over suspend — closing already tears the VM
                // down, discarding whatever suspend would have frozen
                // anyway.
                self.close_vm_window(i);
            } else if suspend_requested && !suspended {
                self.suspend_vm(i);
                acted.push(i);
            } else if resume_requested && suspended {
                self.resume_vm(i);
                acted.push(i);
            }
        }
        // Focuses the first failed row across the batch; on success the
        // window flips to display-only on its own next frame.
        self.focus_first_failed_row(&acted);
    }

    /// Opens `vm`'s 3D view when its machine is set to 3D and drops it
    /// (freeing its GPU resources) when not. The view is composed when it
    /// opens; `repaint` is the viewport it draws in.
    fn sync_scene_3d(
        &self,
        index: usize,
        vm: &mut crate::CocoApp,
        ctx: &egui::Context,
        repaint: egui::ViewportId,
    ) {
        match (vm.view_3d, vm.scene_3d.is_some()) {
            (true, false) => {
                vm.scene_3d = Some(crate::scene3d::View3D::open(
                    &self.entries[index].def,
                    self.assets_3d_dir.as_deref(),
                    self.gpu_3d.as_ref(),
                    ctx,
                    repaint,
                ));
            }
            (false, true) => {
                vm.scene_3d = None;
                vm.drop_scene_key();
            }
            _ => {}
        }
    }

    /// The VM window's close box: the power switch for a Running machine
    /// ([`Self::stop_vm`]), but for a Suspended one merely drops the VM
    /// object — the frozen state is already on disk from suspend time.
    pub(crate) fn close_vm_window(&mut self, index: usize) {
        if self.entries[index].suspended {
            self.entries[index]
                .vm
                .as_mut()
                .expect("a suspended window has a live VM")
                .stop_drivewire_host();
            self.entries[index].vm = None;
        } else {
            self.stop_vm(index);
        }
    }
}
