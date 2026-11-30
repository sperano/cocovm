//! The 3D view's procedural room look: an app-wide `config.toml` setting
//! (`room_style`), edited in the Settings dialog's General tab. It is not
//! per VM, because it is a look and not hardware.

/// The room the 3D view draws around the devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum RoomStyle {
    /// Cyan grid to a glowing horizon over a black void.
    NeonFloor,
    /// Green wireframe box: floor, walls and ceiling gridded.
    VectorRoom,
    /// Magenta floor, striped sun on a purple-to-pink sky.
    SunsetGrid,
}

/// Built-in default for `room_style`.
pub(crate) const DEFAULT_ROOM_STYLE: RoomStyle = RoomStyle::NeonFloor;

impl RoomStyle {
    /// Every style, in Settings-dialog order.
    pub(crate) const ALL: [RoomStyle; 3] = [
        RoomStyle::NeonFloor,
        RoomStyle::VectorRoom,
        RoomStyle::SunsetGrid,
    ];

    /// `config.toml`'s spelling, matching the serde `kebab-case` names.
    pub(crate) const fn config_name(self) -> &'static str {
        match self {
            RoomStyle::NeonFloor => "neon-floor",
            RoomStyle::VectorRoom => "vector-room",
            RoomStyle::SunsetGrid => "sunset-grid",
        }
    }

    /// The Settings dialog's label.
    pub(crate) const fn label(self) -> &'static str {
        match self {
            RoomStyle::NeonFloor => "Neon floor",
            RoomStyle::VectorRoom => "Vector room",
            RoomStyle::SunsetGrid => "Sunset grid",
        }
    }
}

#[cfg(test)]
#[path = "room_style_test.rs"]
mod tests;
