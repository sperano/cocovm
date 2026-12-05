use super::*;

const EMPTY: [bool; DRIVES] = [false; DRIVES];
const LOADED: [bool; DRIVES] = [true; DRIVES];
/// Drive 0 holds a disk, the others none.
fn first_loaded() -> [bool; DRIVES] {
    std::array::from_fn(|drive| drive == 0)
}

#[test]
fn the_first_frame_draws_each_door_where_its_drive_puts_it() {
    let mut doors = Doors::default();
    let open = doors.advance(0.0, first_loaded());
    let expected: [f32; DRIVES] = std::array::from_fn(|drive| if drive == 0 { 0.0 } else { 1.0 });
    assert_eq!(open, expected);
    assert!(!doors.swinging(first_loaded()));
}

#[test]
fn an_inserted_disk_swings_the_door_shut_over_the_swing_time() {
    let mut doors = Doors::default();
    doors.advance(0.0, EMPTY);
    // Halfway, smoothstep is halfway too.
    assert_eq!(doors.advance(SWING_SECONDS / 2.0, LOADED), [0.5; DRIVES]);
    assert!(doors.swinging(LOADED));
    assert_eq!(doors.advance(SWING_SECONDS / 2.0, LOADED), [0.0; DRIVES]);
    assert!(!doors.swinging(LOADED));
}

#[test]
fn an_ejected_disk_swings_the_door_open_eased_and_stops_there() {
    let mut doors = Doors::default();
    doors.advance(0.0, LOADED);
    let quarter = doors.advance(SWING_SECONDS / 4.0, EMPTY);
    // smoothstep(0.25) = 0.15625.
    assert_eq!(quarter, [0.156_25; DRIVES]);
    assert_eq!(doors.advance(SWING_SECONDS, EMPTY), [1.0; DRIVES]);
    assert!(!doors.swinging(EMPTY));
}

#[test]
fn a_disk_back_in_mid_swing_turns_the_door_around_from_where_it_is() {
    let mut doors = Doors::default();
    doors.advance(0.0, LOADED);
    doors.advance(SWING_SECONDS / 4.0, EMPTY);
    assert_eq!(doors.advance(SWING_SECONDS / 4.0, LOADED), [0.0; DRIVES]);
}

#[test]
fn a_negative_frame_time_moves_no_door() {
    let mut doors = Doors::default();
    doors.advance(0.0, LOADED);
    assert_eq!(doors.advance(-SWING_SECONDS, EMPTY), [0.0; DRIVES]);
    assert!(doors.swinging(EMPTY));
}

#[test]
fn nothing_swings_before_the_first_frame() {
    assert!(!Doors::default().swinging(EMPTY));
}
