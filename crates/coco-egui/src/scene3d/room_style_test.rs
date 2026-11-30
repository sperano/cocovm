use super::{DEFAULT_ROOM_STYLE, RoomStyle};

#[derive(serde::Deserialize)]
struct Wrapper {
    room_style: RoomStyle,
}

#[test]
fn config_names_parse_back_to_their_style() {
    for style in RoomStyle::ALL {
        let text = format!("room_style = \"{}\"", style.config_name());
        let parsed: Wrapper = toml::from_str(&text).expect("a config name parses");
        assert_eq!(parsed.room_style, style, "{text}");
    }
}

#[test]
fn config_names_are_the_documented_spellings() {
    let names = RoomStyle::ALL.map(RoomStyle::config_name);
    assert_eq!(names, ["neon-floor", "vector-room", "sunset-grid"]);
}

#[test]
fn labels_are_the_documented_choices() {
    let labels = RoomStyle::ALL.map(RoomStyle::label);
    assert_eq!(labels, ["Neon floor", "Vector room", "Sunset grid"]);
}

#[test]
fn neon_floor_is_the_default() {
    assert_eq!(DEFAULT_ROOM_STYLE, RoomStyle::NeonFloor);
}
