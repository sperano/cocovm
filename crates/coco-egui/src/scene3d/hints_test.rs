use super::*;

/// Less than [`FADE_SECONDS`]: the fade's first half.
const HALF_FADE: f32 = FADE_SECONDS / 2.0;

#[test]
fn the_hint_names_each_control_and_the_reset_hotkey() {
    assert_eq!(
        hint_text("Cmd+0"),
        "Drag to rotate · Right-drag to pan · Scroll or pinch to zoom · \
         Double-click the screen to focus · Double-click the room or press Cmd+0 to reset"
    );
}

#[test]
fn the_hint_spells_the_reset_hotkey_as_bound() {
    assert!(
        hint_text("Ctrl+Shift+R")
            .ends_with(" · Double-click the room or press Ctrl+Shift+R to reset")
    );
}

#[test]
fn an_undismissed_hint_stays_opaque_however_long_it_shows() {
    let mut hint = CameraHint::default();
    assert!(!hint.advance(FADE_SECONDS * 10.0), "nothing fades");
    assert_eq!(hint.opacity(), 1.0);
}

#[test]
fn a_dismissed_hint_fades_out_over_the_fade_time() {
    let mut hint = CameraHint::default();
    hint.dismiss();
    assert_eq!(hint.opacity(), 1.0, "the fade starts from opaque");
    assert!(hint.advance(HALF_FADE), "still fading");
    assert_eq!(hint.opacity(), 0.5);
    assert!(!hint.advance(HALF_FADE), "faded out");
    assert_eq!(hint.opacity(), 0.0);
    assert!(!hint.advance(HALF_FADE), "stays out");
    assert_eq!(hint.opacity(), 0.0);
}

#[test]
fn dismissing_again_neither_restarts_nor_brings_back_the_hint() {
    let mut hint = CameraHint::default();
    hint.dismiss();
    hint.advance(HALF_FADE);
    hint.dismiss();
    assert_eq!(hint.opacity(), 0.5);
    hint.advance(FADE_SECONDS);
    hint.dismiss();
    assert_eq!(hint.opacity(), 0.0);
}
