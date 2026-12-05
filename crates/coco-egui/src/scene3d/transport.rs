//! The CCR-81's transport as the renderer draws it: its six keys, its
//! cassette door, the cassette's reels and the tape counter, all posed
//! from the GLB's animation clips (`radioshack-ccr81/README.md` in
//! cocovm-3d-assets). The view decides the pose (`tape.rs`); the renderer
//! samples the clips at it (`transport_nodes.rs`) and tells the view how
//! long the clips run ([`TransportTimings`]).
//!
//! The clips are held at a time, never played: a key's `Key <NAME> press`
//! clip at how far the key is down, `Door eject` at how far the door is
//! open (its STOP/EJECT tap only while the door opens), each reel at a
//! point of its `Reels play` loop, and `Counter count` at the reading the
//! counter shows. The counter's Blender drivers do not export: per the
//! README, the reading is kept here, and the clip, one count per frame at
//! the counter node's `clip_counts_per_second`, stands in for them.

use glam::Vec3;

use super::blender::local_axis;

/// How many transport keys the deck has.
pub const KEYS: usize = 6;
/// The keys' names in their nodes (`Key <NAME> | hinge`) and press clips
/// (`Key <NAME> press`), left to right.
pub const KEY_NAMES: [&str; KEYS] = ["RECORD", "PLAY", "REWIND", "FAST-F", "STOP-EJECT", "PAUSE"];
/// Indices into [`KEY_NAMES`].
pub const RECORD: usize = 0;
pub const PLAY: usize = 1;
pub const REWIND: usize = 2;
pub const FAST_FORWARD: usize = 3;
pub const STOP_EJECT: usize = 4;

/// The cassette's two reels.
pub const REELS: usize = 2;
/// Indices into the reels.
pub const SUPPLY: usize = 0;
pub const TAKE_UP: usize = 1;
/// The reels' spin nodes, by reel.
pub const REEL_NODES: [&str; REELS] = [
    "Cassette | supply reel spin",
    "Cassette | take-up reel spin",
];
/// The Blender local axis the reels turn about; positive turns play.
pub const REEL_AXIS_BLENDER: Vec3 = Vec3::Z;

/// The clip that taps STOP/EJECT and swings the door open.
pub const DOOR_CLIP: &str = "Door eject";
/// The door's hinge, which [`DOOR_CLIP`] turns.
pub const DOOR_HINGE_NODE: &str = "Cassette door | hinge";
/// STOP/EJECT's hinge, which [`DOOR_CLIP`] taps.
pub const EJECT_KEY_NODE: &str = "Key STOP-EJECT | hinge";
/// The reels' loops, one per way the tape runs.
pub const REELS_PLAY_CLIP: &str = "Reels play";
pub const REELS_REWIND_CLIP: &str = "Reels rewind";
pub const REELS_FAST_FORWARD_CLIP: &str = "Reels fast-forward";
/// The counter's clip: readings 000 to 999 and back to 000.
pub const COUNTER_CLIP: &str = "Counter count";
/// The node carrying the counter's extras.
pub const COUNTER_NODE: &str = "Counter | mechanism";
/// Its extra: readings the counter clip covers a second.
pub const CLIP_COUNTS_PER_SECOND: &str = "clip_counts_per_second";
/// Its extra: counts per turn of the take-up reel.
pub const COUNTS_PER_TAKE_UP_TURN: &str = "counts_per_takeup_turn";
/// Its extra: the reading with the take-up reel at rest.
pub const COUNT_OFFSET: &str = "count_offset";
/// How many readings the counter shows before it wraps: three digits.
pub const COUNTER_READINGS: f32 = 1000.0;
/// What starts the names of the cassette's own nodes, hidden while the
/// deck holds no tape.
pub const CASSETTE_PREFIX: &str = "Cassette | ";

/// The press clip of key `name`.
pub fn key_clip(name: &str) -> String {
    format!("Key {name} press")
}

/// The glTF local axis the reels turn about.
pub fn reel_axis() -> Vec3 {
    local_axis(REEL_AXIS_BLENDER)
}

/// How the renderer draws the transport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransportPose {
    /// Each key's press clip time, in seconds: 0 up, the clip's length
    /// down.
    pub keys: [f32; KEYS],
    /// The [`DOOR_CLIP`] time, in seconds: 0 shut.
    pub door: f32,
    /// Whether [`DOOR_CLIP`] also poses STOP/EJECT (while the door opens).
    pub eject_tap: bool,
    /// Where each reel is in its [`REELS_PLAY_CLIP`] loop: 0 at rest, up
    /// to 1 a whole loop on.
    pub reels: [f32; REELS],
    /// The counter's reading, before the counter node's offset; wraps
    /// every [`COUNTER_READINGS`].
    pub counter: f32,
    /// Whether the cassette shows.
    pub cassette: bool,
}

impl TransportPose {
    /// The pose the asset is modeled in, and the renderer uploads.
    pub const REST: TransportPose = TransportPose {
        keys: [0.0; KEYS],
        door: 0.0,
        eject_tap: false,
        reels: [0.0; REELS],
        counter: 0.0,
        cassette: true,
    };
}

impl Default for TransportPose {
    fn default() -> Self {
        Self::REST
    }
}

/// How fast each reel turns in one way the tape runs, in turns a second
/// (positive plays).
pub type ReelRates = [f32; REELS];

/// What the view needs of the clips to pose the transport: how long they
/// run and how fast they turn. A clip the asset lacks counts as 0 long
/// and 0 fast, so its part never moves.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TransportTimings {
    /// Each key's press clip length, in seconds.
    pub key_press: [f32; KEYS],
    /// [`DOOR_CLIP`]'s length, in seconds.
    pub door: f32,
    /// How many turns each reel makes over its [`REELS_PLAY_CLIP`] loop;
    /// 0 for a reel without one.
    pub reel_loop_turns: [f32; REELS],
    /// The reels while the tape plays, rewinds and fast-forwards.
    pub play: ReelRates,
    pub rewind: ReelRates,
    pub fast_forward: ReelRates,
    /// How fast the counter counts while the tape plays, in counts a
    /// second: the take-up reel's play rate times the counts a turn.
    pub counts_per_play_second: f32,
}
