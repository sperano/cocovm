//! The keys the emulated matrix holds reach the 3D view's renderer each
//! frame (`window_highlight_test` covers the renderer drawing them down).

use coco_core::keyboard as kbd;

use crate::scene3d::{Action, KeyMatrix, Part};

use super::harness::*;

/// The keys the 3D view's window is asked to draw down, once the last
/// frame's callbacks are prepared.
fn rendered_keys(harness: &AppHarness, (host, device, queue): &Gpu) -> Vec<KeyMatrix> {
    let shapes = harness.output().shapes.clone();
    crate::scene3d::test_prepared_keys(host, device, queue, &harness.ctx, shapes)
}

#[test]
fn a_key_held_in_the_matrix_reaches_the_renderer_until_released() {
    let mut harness = boot_harness();
    let gpu = open_3d(&mut harness);
    assert_eq!(rendered_keys(&harness, &gpu), [KeyMatrix::default()]);
    let (a, _) = kbd::char_key('A').unwrap();
    let a_held = {
        let mut keyboard = kbd::Keyboard::new();
        keyboard.set(a, true);
        KeyMatrix::new(keyboard.rows())
    };
    let app = harness.state_mut();
    app.apply_scene_actions(&[Action::Press(Part::Key(a))]);
    harness.step();
    assert_eq!(rendered_keys(&harness, &gpu), [a_held]);
    let app = harness.state_mut();
    app.apply_scene_actions(&[Action::Release(Part::Key(a))]);
    harness.step();
    assert_eq!(rendered_keys(&harness, &gpu), [KeyMatrix::default()]);
}
